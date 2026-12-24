// Import the strict parser - Purpose: All inputs go through it
use crate::strict_json::strict_json_parse;
// Import the derive macros - Purpose: Typed forms of the files
use serde::{Deserialize, Serialize};
// Import the ordered set - Purpose: Find repeated model names
use std::collections::BTreeSet;

// Define the constant for small files - Purpose: Obligation and event files
pub const INPUT_FILES_SMALL_LIMIT: u64 = 1_048_576;
// Define the constant for large files - Purpose: Registry and ledger files
pub const INPUT_FILES_LARGE_LIMIT: u64 = 16_777_216;

// Derive the reading traits - Purpose: Read from JSON
#[derive(Debug, Deserialize)]
// Refuse unknown fields - Purpose: A misspelled field must not be ignored
#[serde(deny_unknown_fields)]
// Define the obligation file - Purpose: What had to be removed
pub struct Obligation {
    // Field for the format version - Purpose: Must be 1
    pub schema_version: String,
    // Field for the identifier - Purpose: Links the ledger entries
    pub obligation_identifier: String,
    // Field for the affected snapshots - Purpose: Models that used any of them are affected
    pub affected_snapshot_hashes: Vec<String>,
    // Field for the date - Purpose: Supplied by the user and given no legal meaning
    pub obligation_date: String,
    // Field for a free note - Purpose: Optional
    #[serde(default)]
    // Hold the note - Purpose: Never used in a gate
    pub description: Option<String>,
}

// Derive the reading traits - Purpose: Read from JSON
#[derive(Debug, Deserialize)]
// Refuse unknown fields - Purpose: A misspelled field must not be ignored
#[serde(deny_unknown_fields)]
// Define one registry model - Purpose: What the registry says
pub struct Model {
    // Field for the name - Purpose: Unique in one export
    pub model_identifier: String,
    // Field for the training snapshots - Purpose: Absent or empty means unknown lineage
    #[serde(default)]
    // Hold the snapshots - Purpose: Compared with the affected set
    pub snapshot_hashes: Vec<String>,
    // Field for the registry status - Purpose: Printed only
    pub status: String,
    // Field for the serving flag - Purpose: Required because a missing answer is not a no
    pub deployed: bool,
}

// Derive the reading traits - Purpose: Read from JSON
#[derive(Debug, Deserialize)]
// Refuse unknown fields - Purpose: A misspelled field must not be ignored
#[serde(deny_unknown_fields)]
// Define the registry export - Purpose: A snapshot of the registry
pub struct RegistryExport {
    // Field for the format version - Purpose: Must be 1
    pub schema_version: String,
    // Field for the export time - Purpose: Shows how old the facts are
    pub export_time: String,
    // Field for the registry name - Purpose: Optional
    #[serde(default)]
    // Hold the name - Purpose: Informational
    pub registry_name: Option<String>,
    // Field for the models - Purpose: May be empty
    pub models: Vec<Model>,
}

// Derive the reading and writing traits - Purpose: Events are stored in the ledger
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
// Refuse unknown fields - Purpose: A misspelled field must not be ignored
#[serde(deny_unknown_fields)]
// Define one event - Purpose: One thing that happened
pub struct Event {
    // Field for the format version - Purpose: Must be 1
    pub schema_version: String,
    // Field for the kind - Purpose: One of the three event types
    pub event_type: EventType,
    // Field for the obligation - Purpose: Which obligation this belongs to
    pub obligation_identifier: String,
    // Field for the date - Purpose: When it happened, as the user states it
    pub event_date: String,
    // Field for affected snapshots - Purpose: Only on obligation_recorded
    #[serde(default, skip_serializing_if = "Option::is_none")]
    // Hold the snapshots - Purpose: Compared with the obligation file
    pub affected_snapshot_hashes: Option<Vec<String>>,
    // Field for the model - Purpose: Only on replacement and retirement events
    #[serde(default, skip_serializing_if = "Option::is_none")]
    // Hold the model name - Purpose: The subject of the event
    pub model_identifier: Option<String>,
    // Field for a free note - Purpose: Optional
    #[serde(default, skip_serializing_if = "Option::is_none")]
    // Hold the note - Purpose: Never used in a gate
    pub note: Option<String>,
}

// Derive the common traits - Purpose: Compare and write the kind
#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq)]
// Use snake case names - Purpose: Matches the file format
#[serde(rename_all = "snake_case")]
// Define the event type - Purpose: The closed list of kinds
pub enum EventType {
    // The obligation itself - Purpose: Opens the record
    ObligationRecorded,
    // A replacement model - Purpose: Trained on clean data
    ReplacementRecorded,
    // A retirement - Purpose: An affected model was taken out of service
    RetirementRecorded,
}

// Define a function called input_files_check_text with a name and value - Purpose: Names must be visible and short
fn input_files_check_text(field: &str, value: &str) -> Result<(), String> {
    // Refuse blank, long or control text - Purpose: Such a value cannot be read in a report
    if value.trim().is_empty() || value.len() > 256 || value.chars().any(char::is_control) { return Err(format!("{field} must be 1 to 256 visible characters")); }
    // Accept - Purpose: The value is usable
    Ok(())
}

// Define a function called input_files_check_hash with a value - Purpose: One spelling per snapshot so matches are never missed
pub fn input_files_check_hash(value: &str) -> Result<(), String> {
    // Split at the colon - Purpose: Name then digits
    let good = value.split_once(':').is_some_and(|(name, digits)| {
        // Check the name - Purpose: Short lowercase
        let name_good = (1..=32).contains(&name.len()) && name.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_');
        // Check both parts - Purpose: Digits are lowercase hexadecimal
        name_good && (8..=128).contains(&digits.len()) && digits.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    });
    // Return the verdict - Purpose: With the expected form
    if good { Ok(()) } else { Err(format!("snapshot hash {value:?} is not name:lowercase_hexadecimal (8 to 128 digits)")) }
}

// Define a function called input_files_check_date with a name and value - Purpose: Dates are compared as text so the form must be exact
fn input_files_check_date(field: &str, value: &str) -> Result<(), String> {
    // Take the bytes - Purpose: Fixed positions
    let bytes = value.as_bytes();
    // Check the shape - Purpose: Four digits, two, two
    let shaped = bytes.len() == 10 && bytes.iter().enumerate().all(|(at, byte)| if at == 4 || at == 7 { *byte == b'-' } else { byte.is_ascii_digit() });
    // Check the calendar - Purpose: Only when the shape is right
    let real = shaped && {
        // Read the three numbers - Purpose: Safe because the shape was checked
        let (year, month, day): (u32, u32, u32) = (value[0..4].parse().unwrap_or(0), value[5..7].parse().unwrap_or(0), value[8..10].parse().unwrap_or(0));
        // Decide the leap year - Purpose: February length
        let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        // Find the month length - Purpose: Zero for an impossible month
        let length = match month { 1 | 3 | 5 | 7 | 8 | 10 | 12 => 31, 4 | 6 | 9 | 11 => 30, 2 if leap => 29, 2 => 28, _ => 0 };
        // Check the day - Purpose: Inside the month
        day >= 1 && day <= length
    };
    // Return the verdict - Purpose: With the expected form
    if real { Ok(()) } else { Err(format!("{field} must be a real date written YYYY-MM-DD")) }
}

// Define a function called input_files_typed with bytes - Purpose: Strict parse then typed form
fn input_files_typed<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T, String> {
    // Parse strictly and convert - Purpose: Repeated keys and unknown fields are refused
    serde_json::from_value(strict_json_parse(bytes)?).map_err(|error| error.to_string())
}

// Define a function called input_files_check_version with a version - Purpose: Only format 1 exists
fn input_files_check_version(version: &str) -> Result<(), String> {
    // Compare the version - Purpose: Refuse anything else
    if version == "1" { Ok(()) } else { Err("schema_version must be \"1\"".into()) }
}

// Define a function called input_files_check_hashes with a list - Purpose: A required list of snapshot hashes
fn input_files_check_hashes(list: &[String]) -> Result<(), String> {
    // Refuse an empty or huge list - Purpose: Nothing to match or too much to check
    if list.is_empty() || list.len() > 10_000 { return Err("affected_snapshot_hashes must hold 1 to 10000 items".into()); }
    // Check each item - Purpose: Same spelling rule everywhere
    list.iter().try_for_each(|item| input_files_check_hash(item))
}

// Define a function called input_files_obligation with bytes - Purpose: Read and validate the obligation file
pub fn input_files_obligation(bytes: &[u8]) -> Result<Obligation, String> {
    // Read the typed form - Purpose: Strict
    let obligation: Obligation = input_files_typed(bytes)?;
    // Check the version - Purpose: Format 1
    input_files_check_version(&obligation.schema_version)?;
    // Check the identifier - Purpose: Visible text
    input_files_check_text("obligation_identifier", &obligation.obligation_identifier)?;
    // Check the hashes - Purpose: Strict form
    input_files_check_hashes(&obligation.affected_snapshot_hashes)?;
    // Check the date - Purpose: Real calendar date
    input_files_check_date("obligation_date", &obligation.obligation_date)?;
    // Return it - Purpose: Valid
    Ok(obligation)
}

// Define a function called input_files_registry with bytes - Purpose: Read and validate the registry export
pub fn input_files_registry(bytes: &[u8]) -> Result<RegistryExport, String> {
    // Read the typed form - Purpose: Strict
    let registry: RegistryExport = input_files_typed(bytes)?;
    // Check the version - Purpose: Format 1
    input_files_check_version(&registry.schema_version)?;
    // Check the time text - Purpose: Must start with a date so it can be compared
    input_files_check_date("the start of export_time", registry.export_time.get(0..10).unwrap_or(""))?;
    // Check the whole time text - Purpose: It is printed in the report
    input_files_check_text("export_time", &registry.export_time)?;
    // Start the set of names - Purpose: Find repeats
    let mut seen = BTreeSet::new();
    // Loop over the models - Purpose: Check each
    for model in &registry.models {
        // Check the name - Purpose: Visible text
        input_files_check_text("model_identifier", &model.model_identifier)?;
        // Refuse a repeated name - Purpose: Two answers for one model cannot both be trusted
        if !seen.insert(&model.model_identifier) { return Err(format!("model {:?} appears more than once", model.model_identifier)); }
        // Check each hash - Purpose: A badly spelled hash would hide a match
        model.snapshot_hashes.iter().try_for_each(|item| input_files_check_hash(item))?;
    }
    // Return it - Purpose: Valid
    Ok(registry)
}

// Define a function called input_files_check_event with an event - Purpose: The rules that depend on the kind
pub fn input_files_check_event(event: &Event) -> Result<(), String> {
    // Check the version - Purpose: Format 1
    input_files_check_version(&event.schema_version)?;
    // Check the identifier - Purpose: Visible text
    input_files_check_text("obligation_identifier", &event.obligation_identifier)?;
    // Check the date - Purpose: Real calendar date
    input_files_check_date("event_date", &event.event_date)?;
    // Choose the fields by kind - Purpose: Each kind has exactly its own fields
    match (event.event_type, &event.affected_snapshot_hashes, &event.model_identifier) {
        // The obligation event - Purpose: Lists snapshots and names no model
        (EventType::ObligationRecorded, Some(list), None) => input_files_check_hashes(list),
        // The model events - Purpose: Name a model and list no snapshots
        (EventType::ReplacementRecorded | EventType::RetirementRecorded, None, Some(name)) => input_files_check_text("model_identifier", name),
        // Anything else - Purpose: Wrong fields
        _ => Err("obligation_recorded takes affected_snapshot_hashes only; the other events take model_identifier only".into()),
    }
}

// Define a function called input_files_event with bytes - Purpose: Read and validate an event file
pub fn input_files_event(bytes: &[u8]) -> Result<Event, String> {
    // Read the typed form - Purpose: Strict
    let event: Event = input_files_typed(bytes)?;
    // Check the rules - Purpose: By kind
    input_files_check_event(&event)?;
    // Return it - Purpose: Valid
    Ok(event)
}
