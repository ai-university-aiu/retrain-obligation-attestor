// Load the shared helpers - Purpose: File texts
mod support;
// Import the helpers - Purpose: Used here
use support::*;
// Import the command runner - Purpose: The part under test
use retrain_obligation_attestor::command_line::command_line_execute;
// Import the storage door - Purpose: Replaced by a stand-in
use retrain_obligation_attestor::storage::{Storage, StorageFailure, StoredObject};
// Import interior mutability - Purpose: The stand-in records calls
use std::cell::RefCell;
// Import the ordered map - Purpose: The stand-in keeps objects
use std::collections::BTreeMap;

// Define the structure StandInStorage - Purpose: A hand written mock that logs every call
#[derive(Default)]
// Name the structure - Purpose: The mock used by the London School tests
struct StandInStorage {
    // Field with the stored objects - Purpose: The fake files
    objects: RefCell<BTreeMap<String, Vec<u8>>>,
    // Field with the calls - Purpose: Checked by the tests
    calls: RefCell<Vec<String>>,
    // Field that forces a write conflict - Purpose: Simulate another writer
    conflict: bool,
}

// Implement the storage trait - Purpose: So the command line can use the stand-in
impl Storage for StandInStorage {
    // Define read - Purpose: Log then serve
    fn storage_read(&self, location: &str, _limit: u64) -> Result<Option<StoredObject>, StorageFailure> {
        // Log the call - Purpose: For assertions
        self.calls.borrow_mut().push(format!("read {location}"));
        // Serve the object - Purpose: Missing gives none
        Ok(self.objects.borrow().get(location).map(|bytes| StoredObject { bytes: bytes.clone(), version: "one".into() }))
    }
    // Define write - Purpose: Log then store
    fn storage_write_if_unchanged(&self, location: &str, bytes: &[u8], previous: Option<&StoredObject>) -> Result<(), StorageFailure> {
        // Log the call - Purpose: Includes whether a previous version was named
        self.calls.borrow_mut().push(format!("write {location} {}", if previous.is_some() { "update" } else { "create" }));
        // Simulate a conflict - Purpose: Another writer got there first
        if self.conflict { return Err(StorageFailure::storage_unreadable("changed by another writer")); }
        // Store the bytes - Purpose: Serve them later
        self.objects.borrow_mut().insert(location.to_string(), bytes.to_vec());
        // Succeed - Purpose: Written
        Ok(())
    }
}

// Define a function called arguments - Purpose: Turn texts into owned arguments
fn arguments(list: &[&str]) -> Vec<String> { list.iter().map(|item| item.to_string()).collect() }

// Define a function called stand_in_with_event - Purpose: A stand-in holding one event file
fn stand_in_with_event(kind: &str, conflict: bool) -> StandInStorage {
    // Make the stand-in - Purpose: Possibly conflicting
    let storage = StandInStorage { conflict, ..Default::default() };
    // Store the event - Purpose: Under a cloud style name
    storage.objects.borrow_mut().insert("s3://b/event.json".into(), event_text(kind, "old_model").into_bytes());
    // Return it - Purpose: Ready
    storage
}

// Define the constant RECORD - Purpose: The record arguments
const RECORD: [&str; 5] = ["record", "--ledger", "s3://b/ledger.jsonl", "--event", "s3://b/event.json"];

// Mark a test - Purpose: Creation
#[test]
// Define the test - Purpose: A first record reads the event and ledger and then creates
fn first_record_creates_the_ledger() {
    // Make the stand-in - Purpose: No ledger yet
    let storage = stand_in_with_event("obligation_recorded", false);
    // Run record - Purpose: Through the library
    assert_eq!(command_line_execute(&arguments(&RECORD), &storage).code, 0);
    // Check the exact calls - Purpose: Nothing else is touched
    assert_eq!(*storage.calls.borrow(), ["read s3://b/event.json", "read s3://b/ledger.jsonl", "write s3://b/ledger.jsonl create"]);
}

// Mark a test - Purpose: Conflict
#[test]
// Define the test - Purpose: A conflicting write gives exit 3
fn write_conflict_is_reported() {
    // Make the stand-in - Purpose: Writes fail
    let storage = stand_in_with_event("obligation_recorded", true);
    // Expect exit 3 - Purpose: The location could not be written
    assert_eq!(command_line_execute(&arguments(&RECORD), &storage).code, 3);
}

// Mark a test - Purpose: No write on refusal
#[test]
// Define the test - Purpose: A refused event never calls write
fn refused_record_does_not_write() {
    // Make the stand-in - Purpose: Retirement without an obligation
    let storage = stand_in_with_event("retirement_recorded", false);
    // Expect a finding - Purpose: Refused
    assert_eq!(command_line_execute(&arguments(&RECORD), &storage).code, 1);
    // No write call - Purpose: The ledger is untouched
    assert!(storage.calls.borrow().iter().all(|call| call.starts_with("read")));
}

// Mark a test - Purpose: Read only check
#[test]
// Define the test - Purpose: Check reads three files and writes none
fn check_only_reads() {
    // Make the stand-in - Purpose: Inputs without a ledger
    let storage = StandInStorage::default();
    // Store the obligation - Purpose: Input one
    storage.objects.borrow_mut().insert("o".into(), obligation_text().into_bytes());
    // Store the registry - Purpose: Input two
    storage.objects.borrow_mut().insert("r".into(), registry_text(&[]).into_bytes());
    // A missing ledger is unreadable - Purpose: Exit 3
    assert_eq!(command_line_execute(&arguments(&["check", "--obligation", "o", "--registry", "r", "--ledger", "l"]), &storage).code, 3);
    // Only reads happened - Purpose: Check never writes
    assert_eq!(*storage.calls.borrow(), ["read o", "read r", "read l"]);
}
