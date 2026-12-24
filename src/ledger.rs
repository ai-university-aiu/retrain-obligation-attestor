// Import the event types - Purpose: Entries carry events
use crate::input_files::{input_files_check_event, Event};
// Import the strict parser - Purpose: Repeated keys are refused here too
use crate::strict_json::strict_json_parse;
// Import the derive macros - Purpose: Entries are read and written
use serde::{Deserialize, Serialize};
// Import the hash function - Purpose: SHA-256
use sha2::{Digest, Sha256};

// Derive the common traits - Purpose: Read, write and copy entries
#[derive(Debug, Clone, Deserialize, Serialize)]
// Refuse unknown fields - Purpose: Nothing may hide inside an entry
#[serde(deny_unknown_fields)]
// Define one ledger entry - Purpose: One link of the chain
pub struct LedgerEntry {
    // Field for the position - Purpose: Starts at 1
    pub sequence: u64,
    // Field for the link - Purpose: Hash of the entry before
    pub previous_hash: String,
    // Field for the event - Purpose: What happened
    pub event: Event,
    // Field for this entry hash - Purpose: Covers the three fields above
    pub entry_hash: String,
}

// Define the verified ledger - Purpose: Entries plus the newest hash
#[derive(Debug)]
// Define the structure - Purpose: Result of a good chain
pub struct Ledger {
    // Field for the entries - Purpose: In order
    pub entries: Vec<LedgerEntry>,
    // Field for the head - Purpose: Newest entry hash, or sixty-four zeros when empty
    pub head_hash: String,
}

// Define a function called ledger_start_hash - Purpose: The link value of the first entry
pub fn ledger_start_hash() -> String { format!("sha256:{}", "0".repeat(64)) }

// Define a function called ledger_entry_hash with the three hashed fields - Purpose: Hash the canonical form
pub fn ledger_entry_hash(sequence: u64, previous_hash: &str, event: &Event) -> String {
    // Build the value - Purpose: The library keeps object keys in sorted order
    let value = serde_json::json!({"sequence": sequence, "previous_hash": previous_hash, "event": event});
    // Hash the compact text - Purpose: Same bytes on every machine
    let digest = Sha256::digest(value.to_string().as_bytes());
    // Write the hexadecimal form - Purpose: With the algorithm name
    format!("sha256:{}", digest.iter().map(|byte| format!("{byte:02x}")).collect::<String>())
}

// Define a function called ledger_line with an entry - Purpose: The one canonical text of an entry
pub fn ledger_line(entry: &LedgerEntry) -> String {
    // Turn it into a value and print it compactly - Purpose: Sorted keys
    serde_json::json!(entry).to_string()
}

// Define a function called ledger_verify with bytes - Purpose: Check every link and return the entries
pub fn ledger_verify(bytes: &[u8]) -> Result<Ledger, String> {
    // Start an empty ledger - Purpose: Entries are added when proven good
    let mut ledger = Ledger { entries: Vec::new(), head_hash: ledger_start_hash() };
    // An empty file is an empty ledger - Purpose: Nothing to check
    if bytes.is_empty() { return Ok(ledger); }
    // Require a final line break - Purpose: A missing one means a partial write or an edit
    let Some(body) = bytes.strip_suffix(b"\n") else { return Err("the last line is incomplete".into()) };
    // Loop over the lines - Purpose: In order
    for (index, line) in body.split(|byte| *byte == b'\n').enumerate() {
        // Count from one - Purpose: For messages and sequence
        let number = index as u64 + 1;
        // Parse the line strictly - Purpose: Repeated keys are refused
        let value = strict_json_parse(line).map_err(|_| format!("line {number} is not a valid entry"))?;
        // Convert to an entry - Purpose: Unknown fields are refused
        let entry: LedgerEntry = serde_json::from_value(value).map_err(|_| format!("line {number} is not a valid entry"))?;
        // Require the canonical bytes - Purpose: Any change of spelling is an edit
        if ledger_line(&entry).as_bytes() != line { return Err(format!("line {number} is not in canonical form")); }
        // Require the event rules - Purpose: A hand written entry must still make sense
        input_files_check_event(&entry.event).map_err(|reason| format!("line {number}: {reason}"))?;
        // Require the position - Purpose: No gaps or repeats
        if entry.sequence != number { return Err(format!("line {number} has the wrong sequence number")); }
        // Require the link - Purpose: Order is fixed
        if entry.previous_hash != ledger.head_hash { return Err(format!("line {number} does not link to the line before")); }
        // Require the hash - Purpose: Content is fixed
        if entry.entry_hash != ledger_entry_hash(entry.sequence, &entry.previous_hash, &entry.event) { return Err(format!("line {number} does not match its own hash")); }
        // Move the head - Purpose: This entry is good
        ledger.head_hash = entry.entry_hash.clone();
        // Keep the entry - Purpose: For the caller
        ledger.entries.push(entry);
    }
    // Return the ledger - Purpose: All links are good
    Ok(ledger)
}

// Define a function called ledger_refusal with the ledger and a new event - Purpose: The rules of record
pub fn ledger_refusal(ledger: &Ledger, event: &Event) -> Option<String> {
    // Define the obligation test - Purpose: Same identifier
    let same = |entry: &&LedgerEntry| entry.event.obligation_identifier == event.obligation_identifier;
    // Refuse a repeat of the same type and subject - Purpose: For an obligation the subject is absent, so a second one is refused
    if ledger.entries.iter().filter(same).any(|entry| entry.event.event_type == event.event_type && entry.event.model_identifier == event.model_identifier) { return Some("this entry is already recorded".into()); }
    // Refuse a model event with no obligation - Purpose: There is nothing for it to belong to
    if event.model_identifier.is_some() && !ledger.entries.iter().filter(same).any(|entry| entry.event.affected_snapshot_hashes.is_some()) { return Some("the obligation is not recorded yet".into()); }
    // Accept - Purpose: No rule is broken
    None
}
