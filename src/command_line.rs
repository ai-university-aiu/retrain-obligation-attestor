// Import the check parts - Purpose: Gates and text form
use crate::check::{check_evaluate, check_text};
// Import the input readers - Purpose: Validate the three inputs
use crate::input_files::{input_files_event, input_files_obligation, input_files_registry, INPUT_FILES_LARGE_LIMIT, INPUT_FILES_SMALL_LIMIT};
// Import the ledger parts - Purpose: Verify and extend the chain
use crate::ledger::{ledger_entry_hash, ledger_line, ledger_refusal, ledger_verify, LedgerEntry};
// Import the storage door - Purpose: All reading and writing
use crate::storage::{Storage, StorageFailure, StoredObject};
// Import the argument parser - Purpose: Commands and options
use clap::{Parser, Subcommand, ValueEnum};

// Define the outcome - Purpose: What a command produced
pub struct Outcome {
    // Field for the exit code - Purpose: 0 to 4
    pub code: i32,
    // Field for standard output - Purpose: The report
    pub output: String,
    // Field for standard error - Purpose: Messages
    pub message: String,
}

// Derive the parser - Purpose: Read the arguments
#[derive(Parser)]
// Name the program - Purpose: Shown in help
#[command(name = "retrain_obligation_attestor", version, about = "Check that models trained on removed data are retired, undeployed and replaced.")]
// Define the argument root - Purpose: One subcommand
struct Arguments {
    // Mark the subcommand - Purpose: Required
    #[command(subcommand)]
    // Field for the command - Purpose: What to do
    command: Command,
}

// Derive the subcommands - Purpose: The three commands
#[derive(Subcommand)]
// Use snake case names - Purpose: Matches the contract
#[command(rename_all = "snake_case")]
// Define the commands - Purpose: The closed list
enum Command {
    // Describe the check command - Purpose: Apply every gate
    Check {
        // Declare the obligation option - Purpose: Input file
        #[arg(long)]
        // Field for the obligation location - Purpose: Required
        obligation: String,
        // Declare the registry option - Purpose: Input file
        #[arg(long)]
        // Field for the registry location - Purpose: Required
        registry: String,
        // Declare the ledger option - Purpose: Input file
        #[arg(long)]
        // Field for the ledger location - Purpose: Required
        ledger: String,
        // Declare the expected head option - Purpose: Detects removed entries
        #[arg(long = "expected_head")]
        // Field for the expected hash - Purpose: Optional
        expected_head: Option<String>,
        // Declare the format option - Purpose: JSON unless asked
        #[arg(long = "output_format", value_enum, default_value = "json")]
        // Field for the format - Purpose: json or text
        output_format: Format,
    },
    // Describe the record command - Purpose: Append one event
    Record {
        // Declare the ledger option - Purpose: Extended in place
        #[arg(long)]
        // Field for the ledger location - Purpose: Required
        ledger: String,
        // Declare the event option - Purpose: Input file
        #[arg(long)]
        // Field for the event location - Purpose: Required
        event: String,
    },
    // Describe the verify command - Purpose: Check the chain only
    VerifyChain {
        // Declare the ledger option - Purpose: Input file
        #[arg(long)]
        // Field for the ledger location - Purpose: Required
        ledger: String,
        // Declare the expected head option - Purpose: Detects removed entries
        #[arg(long = "expected_head")]
        // Field for the expected hash - Purpose: Optional
        expected_head: Option<String>,
    },
}

// Derive the value list - Purpose: Allowed formats
#[derive(Clone, Copy, ValueEnum)]
// Define the format choice - Purpose: Two forms
enum Format {
    // Machine form - Purpose: Default
    Json,
    // Person form - Purpose: Plain lines
    Text,
}

// Define a function called command_line_read with storage, location and limit - Purpose: Read an object that must exist
fn command_line_read(storage: &dyn Storage, location: &str, limit: u64) -> Result<Vec<u8>, StorageFailure> {
    // Read and require presence - Purpose: A missing input is unreadable
    command_line_bounded(storage.storage_read(location, limit)?, location, limit)?.map(|found| found.bytes).ok_or_else(|| StorageFailure::storage_unreadable(&format!("{location} does not exist")))
}

// Define a function called command_line_bounded with an object - Purpose: Enforce the size limit whatever adapter is used
fn command_line_bounded(object: Option<StoredObject>, location: &str, limit: u64) -> Result<Option<StoredObject>, StorageFailure> {
    // Refuse a large object - Purpose: Exit code 2
    if object.as_ref().is_some_and(|found| found.bytes.len() as u64 > limit) { return Err(StorageFailure::storage_too_large(location, limit)); }
    // Pass it on - Purpose: Within the limit
    Ok(object)
}

// Define a function called command_line_schema with a location and reason - Purpose: A schema error message
fn command_line_schema(location: &str, reason: String) -> StorageFailure {
    // Give exit code 2 - Purpose: Schema error
    StorageFailure { code: 2, message: format!("{location}: {reason}") }
}

// Define a function called command_line_run with a command and storage - Purpose: Do the work and give code and output
fn command_line_run(command: Command, storage: &dyn Storage) -> Result<(i32, String), StorageFailure> {
    // Choose by command - Purpose: Three commands
    match command {
        // The check command - Purpose: Read three files and write none
        Command::Check { obligation, registry, ledger, expected_head, output_format } => {
            // Read the obligation - Purpose: Validated
            let wanted = input_files_obligation(&command_line_read(storage, &obligation, INPUT_FILES_SMALL_LIMIT)?).map_err(|reason| command_line_schema(&obligation, reason))?;
            // Read the registry - Purpose: Validated
            let export = input_files_registry(&command_line_read(storage, &registry, INPUT_FILES_LARGE_LIMIT)?).map_err(|reason| command_line_schema(&registry, reason))?;
            // Read and verify the ledger - Purpose: A broken chain is a finding, not a failure to run
            let chain = ledger_verify(&command_line_read(storage, &ledger, INPUT_FILES_LARGE_LIMIT)?);
            // Apply the gates - Purpose: Deterministic
            let report = check_evaluate(&wanted, &export, chain, expected_head.as_deref());
            // Choose the code - Purpose: Failed gates give 1
            let code = if report.findings.is_empty() { 0 } else { 1 };
            // Write the report - Purpose: In the asked form
            let output = match output_format { Format::Json => format!("{:#}\n", serde_json::json!(report)), Format::Text => check_text(&report) };
            // Give both - Purpose: Code and report
            Ok((code, output))
        }
        // The record command - Purpose: Verify then append
        Command::Record { ledger, event } => {
            // Read the event - Purpose: Validated
            let new_event = input_files_event(&command_line_read(storage, &event, INPUT_FILES_SMALL_LIMIT)?).map_err(|reason| command_line_schema(&event, reason))?;
            // Read the ledger if present - Purpose: Missing means empty
            let previous = command_line_bounded(storage.storage_read(&ledger, INPUT_FILES_LARGE_LIMIT)?, &ledger, INPUT_FILES_LARGE_LIMIT)?;
            // Take its bytes - Purpose: Empty when missing
            let mut bytes = previous.as_ref().map(|found| found.bytes.clone()).unwrap_or_default();
            // Verify before extending - Purpose: A broken chain is never appended to
            let chain = ledger_verify(&bytes).map_err(|reason| StorageFailure { code: 1, message: format!("{ledger}: the chain is broken: {reason}") })?;
            // Apply the rules of record - Purpose: Refusals are findings
            if let Some(reason) = ledger_refusal(&chain, &new_event) { return Err(StorageFailure { code: 1, message: format!("not recorded: {reason}") }); }
            // Take the next position - Purpose: One past the last
            let sequence = chain.entries.len() as u64 + 1;
            // Hash the new entry - Purpose: Linked to the head
            let entry_hash = ledger_entry_hash(sequence, &chain.head_hash, &new_event);
            // Build the entry - Purpose: The four fields
            let entry = LedgerEntry { sequence, previous_hash: chain.head_hash, event: new_event, entry_hash };
            // Append its line - Purpose: Old bytes are kept as they are
            bytes.extend_from_slice(format!("{}\n", ledger_line(&entry)).as_bytes());
            // Refuse to grow past the limit - Purpose: The ledger must stay readable
            if bytes.len() as u64 > INPUT_FILES_LARGE_LIMIT { return Err(StorageFailure::storage_too_large(&ledger, INPUT_FILES_LARGE_LIMIT)); }
            // Write safely - Purpose: Only if unchanged
            storage.storage_write_if_unchanged(&ledger, &bytes, previous.as_ref())?;
            // Report the new head - Purpose: Worth keeping elsewhere
            Ok((0, format!("{:#}\n", serde_json::json!({"recorded": true, "sequence": entry.sequence, "head_hash": entry.entry_hash}))))
        }
        // The verify command - Purpose: Chain and optional head
        Command::VerifyChain { ledger, expected_head } => {
            // Read the ledger - Purpose: It must exist
            let chain = ledger_verify(&command_line_read(storage, &ledger, INPUT_FILES_LARGE_LIMIT)?);
            // Judge the chain - Purpose: Broken or head mismatch is a finding
            let (intact, count, head, reason) = match chain {
                // A good chain with the wrong head - Purpose: Entries were removed or rewritten
                Ok(found) if expected_head.as_ref().is_some_and(|head| *head != found.head_hash) => (false, found.entries.len(), Some(found.head_hash), Some("the newest entry hash is not the expected one".to_string())),
                // A good chain - Purpose: Nothing wrong
                Ok(found) => (true, found.entries.len(), Some(found.head_hash), None),
                // A broken chain - Purpose: Say why
                Err(reason) => (false, 0, None, Some(reason)),
            };
            // Write the report - Purpose: JSON
            let output = format!("{:#}\n", serde_json::json!({"intact": intact, "entry_count": count, "head_hash": head, "reason": reason}));
            // Give both - Purpose: Code follows intactness
            Ok((if intact { 0 } else { 1 }, output))
        }
    }
}

// Define a function called command_line_execute with arguments and storage - Purpose: The whole program without the process parts
pub fn command_line_execute(arguments: &[String], storage: &dyn Storage) -> Outcome {
    // Parse the arguments - Purpose: The parser expects the program name first
    let parsed = Arguments::try_parse_from(std::iter::once("retrain_obligation_attestor".to_string()).chain(arguments.iter().cloned()));
    // Choose by the parse result - Purpose: Help is success and a mistake is a configuration error
    match parsed {
        // Help or version - Purpose: Printed to standard output
        Err(error) if !error.use_stderr() => Outcome { code: 0, output: error.to_string(), message: String::new() },
        // A usage mistake - Purpose: Exit code 2
        Err(error) => Outcome { code: 2, output: String::new(), message: error.to_string() },
        // A good command - Purpose: Run it
        Ok(arguments) => match command_line_run(arguments.command, storage) {
            // Finished - Purpose: Report on standard output
            Ok((code, output)) => Outcome { code, output, message: String::new() },
            // Failed - Purpose: Message on standard error
            Err(failure) => Outcome { code: failure.code, output: String::new(), message: format!("{}\n", failure.message) },
        },
    }
}
