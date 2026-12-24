// Import file reading traits - Purpose: Bounded reads
use std::io::{Read, Write};
// Import path types - Purpose: Local files
use std::path::{Path, PathBuf};

// Define a stored object - Purpose: Bytes plus a version used for safe writing
pub struct StoredObject {
    // Field for the content - Purpose: The file bytes
    pub bytes: Vec<u8>,
    // Field for the version - Purpose: Entity tag in the cloud, unused locally
    pub version: String,
}

// Define a storage failure - Purpose: Carries the exit code and a message
#[derive(Debug)]
// Define the structure - Purpose: Two fields
pub struct StorageFailure {
    // Field for the exit code - Purpose: 2 for too large, 3 for unreadable
    pub code: i32,
    // Field for the message - Purpose: Never holds secrets
    pub message: String,
}

// Implement constructors - Purpose: Keep the codes in one place
impl StorageFailure {
    // Define an unreadable location failure - Purpose: Exit code 3
    pub fn storage_unreadable(message: &str) -> Self { StorageFailure { code: 3, message: message.to_string() } }
    // Define a too large failure - Purpose: Exit code 2
    pub fn storage_too_large(location: &str, limit: u64) -> Self { StorageFailure { code: 2, message: format!("{location} is larger than the limit of {limit} bytes") } }
}

// Define the storage trait - Purpose: The only door to stored files
pub trait Storage {
    // Define reading - Purpose: None means the object does not exist
    fn storage_read(&self, location: &str, limit: u64) -> Result<Option<StoredObject>, StorageFailure>;
    // Define safe writing - Purpose: Fails when the object changed since it was read
    fn storage_write_if_unchanged(&self, location: &str, bytes: &[u8], previous: Option<&StoredObject>) -> Result<(), StorageFailure>;
}

// Define the router - Purpose: Chooses the local or cloud adapter by the address form
pub struct StorageRouter;

// Implement the trait for the router - Purpose: Real storage
impl Storage for StorageRouter {
    // Define reading - Purpose: Route by address
    fn storage_read(&self, location: &str, limit: u64) -> Result<Option<StoredObject>, StorageFailure> {
        // Conditional block: a cloud address - Purpose: Needs the optional feature
        if location.contains("://") {
            // Use the cloud adapter - Purpose: Only in a cloud build
            #[cfg(feature = "cloud_storage")]
            // Read from the cloud - Purpose: Same contract as local
            return crate::cloud_storage::cloud_storage_read(location, limit);
            // Refuse in the default build - Purpose: Say how to enable it
            #[cfg(not(feature = "cloud_storage"))]
            // Return the refusal - Purpose: Exit code 3
            return Err(StorageFailure::storage_unreadable("this build reads local files only; build with the cloud_storage feature for gs://, s3:// and abfss://"));
        }
        // Read the local file - Purpose: Bounded
        storage_local_read(Path::new(location), limit)
    }
    // Define safe writing - Purpose: Route by address
    fn storage_write_if_unchanged(&self, location: &str, bytes: &[u8], previous: Option<&StoredObject>) -> Result<(), StorageFailure> {
        // Conditional block: a cloud address - Purpose: Needs the optional feature
        if location.contains("://") {
            // Use the cloud adapter - Purpose: Only in a cloud build
            #[cfg(feature = "cloud_storage")]
            // Write to the cloud - Purpose: Conditional write
            return crate::cloud_storage::cloud_storage_write(location, bytes, previous);
            // Refuse in the default build - Purpose: Say how to enable it
            #[cfg(not(feature = "cloud_storage"))]
            // Return the refusal - Purpose: Exit code 3
            return Err(StorageFailure::storage_unreadable("this build writes local files only; build with the cloud_storage feature for gs://, s3:// and abfss://"));
        }
        // Write the local file - Purpose: Locked and atomic
        storage_local_write(Path::new(location), bytes, previous)
    }
}

// Define a function called storage_local_read with a path and limit - Purpose: Read at most limit bytes
fn storage_local_read(path: &Path, limit: u64) -> Result<Option<StoredObject>, StorageFailure> {
    // Name the failure once - Purpose: Exit code 3
    let unreadable = |error: std::io::Error| StorageFailure::storage_unreadable(&format!("cannot read {}: {error}", path.display()));
    // Look at the path first - Purpose: A pipe or device could block forever
    match std::fs::metadata(path) {
        // A missing file - Purpose: The caller decides what that means
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        // Another problem - Purpose: Unreadable
        Err(error) => return Err(unreadable(error)),
        // Not a regular file - Purpose: Refused
        Ok(found) if !found.is_file() => return Err(StorageFailure::storage_unreadable(&format!("{} is not a regular file", path.display()))),
        // A regular file - Purpose: Read it
        Ok(_) => {}
    }
    // Start an empty buffer - Purpose: Filled by the bounded read
    let mut bytes = Vec::new();
    // Read one byte past the limit - Purpose: Enough to know the file is too large
    std::fs::File::open(path).map_err(unreadable)?.take(limit + 1).read_to_end(&mut bytes).map_err(unreadable)?;
    // Refuse a large file - Purpose: Exit code 2
    if bytes.len() as u64 > limit { return Err(StorageFailure::storage_too_large(&path.display().to_string(), limit)); }
    // Return the object - Purpose: No version is needed locally
    Ok(Some(StoredObject { bytes, version: String::new() }))
}

// Define a function called storage_local_write with a path, bytes and the earlier object - Purpose: Write under a lock and rename into place
fn storage_local_write(path: &Path, bytes: &[u8], previous: Option<&StoredObject>) -> Result<(), StorageFailure> {
    // Follow a link to the real file - Purpose: Renaming must not replace the link itself
    let target = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    // Name the failure once - Purpose: Exit code 3
    let unwritable = |error: std::io::Error| StorageFailure::storage_unreadable(&format!("cannot write {}: {error}", path.display()));
    // Name the helper files - Purpose: Beside the target
    let beside = |ending: &str| PathBuf::from(format!("{}{ending}", target.display()));
    // Take the lock - Purpose: Only one writer may hold this file
    let lock = beside(".lock_file");
    // Create it only if absent - Purpose: An existing one means another writer or a stopped program
    std::fs::OpenOptions::new().write(true).create_new(true).open(&lock).map_err(|error| StorageFailure::storage_unreadable(&format!("cannot lock {}: {error}; if no other record is running, remove the lock file", lock.display())))?;
    // Do the guarded work - Purpose: The lock is removed whatever happens
    let result = (|| {
        // Read the file again under the lock - Purpose: Another writer may have finished first
        let current = storage_local_read(&target, u64::MAX - 1)?;
        // Refuse a change - Purpose: Nothing is overwritten
        if current.map(|found| found.bytes) != previous.map(|found| found.bytes.clone()) { return Err(StorageFailure::storage_unreadable("the ledger changed while this command ran; run it again")); }
        // Name the temporary file - Purpose: Unique to this process
        let temporary = beside(&format!(".{}.temporary_file", std::process::id()));
        // Write and flush the whole content - Purpose: Readers never see half a file
        let written = std::fs::File::create(&temporary).and_then(|mut file| {
            // Keep the permissions of the old file - Purpose: A private ledger stays private
            if let Ok(found) = std::fs::metadata(&target) { file.set_permissions(found.permissions())?; }
            // Write the bytes - Purpose: All of them
            file.write_all(bytes)?;
            // Flush to disk - Purpose: Before the rename
            file.sync_all()
        // Rename the finished file over the ledger - Purpose: The change appears all at once
        }).and_then(|_| std::fs::rename(&temporary, &target));
        // Clean up after a failure - Purpose: No stray files
        if written.is_err() { let _ = std::fs::remove_file(&temporary); }
        // Report the outcome - Purpose: Success or exit code 3
        written.map_err(unwritable)
    // Run the guarded work now - Purpose: Its outcome is kept while the lock is released
    })();
    // Release the lock - Purpose: Allow the next writer
    let _ = std::fs::remove_file(&lock);
    // Return the outcome - Purpose: From the guarded work
    result
}
