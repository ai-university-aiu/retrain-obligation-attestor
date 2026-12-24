// Import the storage types - Purpose: Same contract as local files
use crate::storage::{StorageFailure, StoredObject};
// Import the three builders - Purpose: The only place the vendor clients are named
use object_store::{aws::AmazonS3Builder, azure::MicrosoftAzureBuilder, gcp::GoogleCloudStorageBuilder};
// Import the store pieces - Purpose: Reading and conditional writing
use object_store::{path::Path, ObjectStore, ObjectStoreExt, PutMode, PutOptions, UpdateVersion};
// Import the shared pointer - Purpose: One store type for all three
use std::sync::Arc;

// Define a function called cloud_storage_fail with a location and reason - Purpose: Never copy vendor error text because it may hold secrets
fn cloud_storage_fail(location: &str, reason: &str) -> StorageFailure {
    // Build the failure - Purpose: Exit code 3
    StorageFailure::storage_unreadable(&format!("{location}: {reason}"))
}

// Define a function called cloud_storage_split with a location - Purpose: Turn an address into scheme, bucket, account and key
pub fn cloud_storage_split(location: &str) -> Option<(&str, &str, &str, &str)> {
    // Split off the scheme - Purpose: gs, s3 or abfss
    let (scheme, rest) = location.split_once("://")?;
    // Split bucket from key - Purpose: The first slash
    let (authority, key) = rest.split_once('/')?;
    // Split an Azure account - Purpose: container@account.dfs.core.windows.net
    let (bucket, account) = match authority.split_once('@') { Some((container, host)) if scheme == "abfss" => (container, host.split('.').next()?), Some(_) => return None, None => (authority, "") };
    // Refuse odd keys - Purpose: Empty or dotted segments could name a different object
    let odd = key.split('/').any(|part| part.is_empty() || part == "." || part == "..");
    // Return the parts - Purpose: Only for the three known schemes
    if ["gs", "s3", "abfss"].contains(&scheme) && !bucket.is_empty() && !odd { Some((scheme, bucket, account, key)) } else { None }
}

// Define a function called cloud_storage_open with a location - Purpose: Build the store with the platform's standard settings
fn cloud_storage_open(location: &str) -> Result<(Arc<dyn ObjectStore>, Path), StorageFailure> {
    // Take the address apart - Purpose: Refuse other forms
    let (scheme, bucket, account, key) = cloud_storage_split(location).ok_or_else(|| cloud_storage_fail(location, "not a gs://, s3:// or abfss:// object address"))?;
    // Choose the platform - Purpose: By scheme
    let store: Result<Arc<dyn ObjectStore>, object_store::Error> = match scheme {
        // Amazon - Purpose: Standard environment settings
        "s3" => AmazonS3Builder::from_env().with_bucket_name(bucket).build().map(|built| Arc::new(built) as Arc<dyn ObjectStore>),
        // Microsoft Azure - Purpose: Standard environment settings and the account from the address
        "abfss" => {
            // Start from the environment - Purpose: Name the container
            let builder = MicrosoftAzureBuilder::from_env().with_container_name(bucket);
            // Add the account when given - Purpose: Otherwise the environment names it
            let builder = if account.is_empty() { builder } else { builder.with_account(account) };
            // Build it - Purpose: One common type
            builder.build().map(|built| Arc::new(built) as Arc<dyn ObjectStore>)
        }
        // Google - Purpose: Standard settings, or a local look-alike when STORAGE_EMULATOR_HOST is set
        _ => {
            // Start from the environment - Purpose: Name the bucket
            let mut builder = GoogleCloudStorageBuilder::from_env().with_bucket_name(bucket);
            // Read the emulator variable - Purpose: For local testing only
            let host = std::env::var("STORAGE_EMULATOR_HOST").unwrap_or_default();
            // Conditional block: an emulator is named - Purpose: Send no real credential to it
            if !host.trim().is_empty() {
                // Add the plain web scheme when missing - Purpose: A bare host and port is allowed
                let base = if host.contains("://") { host.trim().to_string() } else { format!("http://{}", host.trim()) };
                // Make a placeholder credential - Purpose: Not a secret and names no account
                let placeholder = object_store::StaticCredentialProvider::new(object_store::gcp::GcpCredential { bearer: "local-emulator-placeholder".to_string() });
                // Point at the emulator - Purpose: Without signing
                builder = builder.with_base_url(&base).with_skip_signature(true).with_credentials(Arc::new(placeholder));
            }
            // Build it - Purpose: One common type
            builder.build().map(|built| Arc::new(built) as Arc<dyn ObjectStore>)
        }
    };
    // Give the store and key - Purpose: Or a plain setup failure
    store.map(|built| (built, Path::from(key))).map_err(|_| cloud_storage_fail(location, "the store could not be set up; check the standard credentials and settings"))
}

// Define a function called cloud_storage_runtime - Purpose: A small runtime for one request
fn cloud_storage_runtime() -> Result<tokio::runtime::Runtime, StorageFailure> {
    // Build it with network and time support - Purpose: Needed by the store client
    tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|_| StorageFailure::storage_unreadable("could not start the network runtime"))
}

// Define a function called cloud_storage_read with a location and limit - Purpose: Read one object if it exists
pub fn cloud_storage_read(location: &str, limit: u64) -> Result<Option<StoredObject>, StorageFailure> {
    // Open the store - Purpose: By scheme
    let (store, key) = cloud_storage_open(location)?;
    // Run the request - Purpose: To completion
    cloud_storage_runtime()?.block_on(async {
        // Ask for the object - Purpose: The answer carries size and version before the bytes
        let answer = match store.get(&key).await {
            // Found - Purpose: Continue
            Ok(answer) => answer,
            // Missing - Purpose: The caller decides
            Err(object_store::Error::NotFound { .. }) => return Ok(None),
            // Any other failure - Purpose: Unreadable
            Err(_) => return Err(cloud_storage_fail(location, "the object could not be read")),
        };
        // Refuse a large object before downloading it - Purpose: Exit code 2
        if answer.meta.size > limit { return Err(StorageFailure::storage_too_large(location, limit)); }
        // Keep the version - Purpose: Needed for the conditional write
        let version = serde_json::json!([answer.meta.e_tag, answer.meta.version]).to_string();
        // Download the bytes - Purpose: The whole object
        let bytes = answer.bytes().await.map_err(|_| cloud_storage_fail(location, "the object could not be downloaded"))?;
        // Return the object - Purpose: With its version
        Ok(Some(StoredObject { bytes: bytes.to_vec(), version }))
    })
}

// Define a function called cloud_storage_write with a location, bytes and the earlier object - Purpose: Write only if unchanged
pub fn cloud_storage_write(location: &str, bytes: &[u8], previous: Option<&StoredObject>) -> Result<(), StorageFailure> {
    // Open the store - Purpose: By scheme
    let (store, key) = cloud_storage_open(location)?;
    // Choose the condition - Purpose: Create only when absent, otherwise update only the version that was read
    let mode = match previous {
        // No earlier object - Purpose: Must still be absent
        None => PutMode::Create,
        // An earlier object - Purpose: Must still be that version
        Some(found) => {
            // Read the saved version parts - Purpose: Written by the read function
            let (e_tag, version): (Option<String>, Option<String>) = serde_json::from_str(&found.version).map_err(|_| cloud_storage_fail(location, "the object version is not known"))?;
            // Build the condition - Purpose: Entity tag or generation
            PutMode::Update(UpdateVersion { e_tag, version })
        }
    };
    // Run the request - Purpose: To completion
    cloud_storage_runtime()?.block_on(async {
        // Send the conditional write - Purpose: A change by another writer is refused by the service
        store.put_opts(&key, bytes.to_vec().into(), PutOptions { mode, ..Default::default() }).await.map(|_| ()).map_err(|_| cloud_storage_fail(location, "the object could not be written, or it changed while this command ran"))
    })
}
