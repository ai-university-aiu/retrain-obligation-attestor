// Import the input types - Purpose: The three inputs
use crate::input_files::{EventType, Obligation, RegistryExport};
// Import the ledger - Purpose: The chain result
use crate::ledger::Ledger;
// Import the derive macro - Purpose: The report is written
use serde::Serialize;
// Import the ordered set - Purpose: Sorted and unique
use std::collections::BTreeSet;

// Define the constant statement - Purpose: Printed in every report so a pass is not misread
pub const CHECK_STATEMENT: &str = "A passing check shows only that the supplied records agree. Retiring a model is not proof of erasure of data, and this tool does not prove that any model forgot anything.";

// Derive the traits - Purpose: Sort and write findings
#[derive(Debug, Serialize, PartialEq, Eq, PartialOrd, Ord)]
// Define one finding or warning - Purpose: A code, a subject and a sentence
pub struct Note {
    // Field for the code - Purpose: Stable whole words
    pub code: &'static str,
    // Field for the subject - Purpose: A model or snapshot, or empty
    pub subject: String,
    // Field for the reason - Purpose: Plain English
    pub message: String,
}

// Derive the writing trait - Purpose: The report is JSON
#[derive(Debug, Serialize)]
// Define the ledger summary - Purpose: What chain was read
pub struct LedgerSummary {
    // Field for intactness - Purpose: False when broken
    pub intact: bool,
    // Field for the count - Purpose: Zero when broken
    pub entry_count: usize,
    // Field for the head - Purpose: Keep it elsewhere to detect truncation
    pub head_hash: Option<String>,
}

// Derive the writing trait - Purpose: The report is JSON
#[derive(Debug, Serialize)]
// Define the report - Purpose: Everything the check found
pub struct CheckReport {
    // Field for the format version - Purpose: Always 1
    pub schema_version: &'static str,
    // Field for the program version - Purpose: Which rules applied
    pub tool_version: &'static str,
    // Field for the obligation - Purpose: Which one was checked
    pub obligation_identifier: String,
    // Field for its date - Purpose: As supplied
    pub obligation_date: String,
    // Field for the export time - Purpose: How old the registry facts are
    pub export_time: String,
    // Field for the verdict - Purpose: passed or failed
    pub verdict: &'static str,
    // Field for failed gates - Purpose: Sorted
    pub findings: Vec<Note>,
    // Field for warnings - Purpose: Sorted
    pub warnings: Vec<Note>,
    // Field for affected models - Purpose: Sorted
    pub affected_models: Vec<String>,
    // Field for clean replacements - Purpose: Sorted
    pub replacement_models: Vec<String>,
    // Field for the chain - Purpose: What was read
    pub ledger: LedgerSummary,
    // Field for the statement - Purpose: No false comfort
    pub statement: &'static str,
}

// Define a function called check_note with three parts - Purpose: Shorten note creation
fn check_note(code: &'static str, subject: &str, message: &str) -> Note {
    // Return the note - Purpose: Owned texts
    Note { code, subject: subject.to_string(), message: message.to_string() }
}

// Define a function called check_evaluate with the inputs - Purpose: Apply every gate
pub fn check_evaluate(obligation: &Obligation, registry: &RegistryExport, chain: Result<Ledger, String>, expected_head: Option<&str>) -> CheckReport {
    // Start the lists - Purpose: Findings fail and warnings do not
    let (mut findings, mut warnings) = (Vec::new(), Vec::new());
    // Take the entries if the chain is good - Purpose: A broken ledger counts for nothing
    let (entries, summary) = match chain {
        // A good chain - Purpose: Use it
        Ok(ledger) => {
            // Compare the expected head - Purpose: Catches removed or rewritten entries
            if expected_head.is_some_and(|head| head != ledger.head_hash) { findings.push(check_note("expected_head_mismatch", "", "the newest entry hash is not the expected one")); }
            // Summarize it - Purpose: For the report
            let summary = LedgerSummary { intact: true, entry_count: ledger.entries.len(), head_hash: Some(ledger.head_hash) };
            // Give both - Purpose: Entries and summary
            (ledger.entries, summary)
        }
        // A broken chain - Purpose: Fail and ignore its content
        Err(reason) => {
            // Report it - Purpose: Named finding
            findings.push(check_note("ledger_chain_broken", "", &reason));
            // Give no entries - Purpose: Nothing in it is trusted
            (Vec::new(), LedgerSummary { intact: false, entry_count: 0, head_hash: None })
        }
    };
    // Keep this obligation's events - Purpose: Other obligations are not relevant
    let events: Vec<_> = entries.iter().map(|entry| &entry.event).filter(|event| event.obligation_identifier == obligation.obligation_identifier).collect();
    // Collect the affected hashes - Purpose: A set for fast overlap
    let affected: BTreeSet<&String> = obligation.affected_snapshot_hashes.iter().collect();
    // Find the obligation record - Purpose: There is at most one in a ledger this program wrote
    let records: Vec<_> = events.iter().filter(|event| event.event_type == EventType::ObligationRecorded).collect();
    // Require a record - Purpose: The append-only record is the reference
    if records.is_empty() { findings.push(check_note("obligation_not_recorded", &obligation.obligation_identifier, "the ledger has no obligation_recorded entry for this obligation")); }
    // Require it to agree with the file - Purpose: The file may have been edited since
    if records.iter().any(|event| event.event_date != obligation.obligation_date || event.affected_snapshot_hashes.iter().flatten().collect::<BTreeSet<_>>() != affected) { findings.push(check_note("obligation_differs_from_ledger", &obligation.obligation_identifier, "the obligation file and the ledger record list different snapshots or dates")); }
    // Define the model event lookup - Purpose: Models named by one kind of event
    let named = |kind: EventType| -> BTreeSet<&String> { events.iter().filter(|event| event.event_type == kind).filter_map(|event| event.model_identifier.as_ref()).collect() };
    // Find the retired models - Purpose: From the ledger
    let retired = named(EventType::RetirementRecorded);
    // Start the affected list - Purpose: Filled below
    let mut affected_models = BTreeSet::new();
    // Loop over the models - Purpose: Apply the model gates
    for model in &registry.models {
        // Take the name - Purpose: Used several times
        let name = &model.model_identifier;
        // Fail unknown lineage - Purpose: Missing information is never good news
        if model.snapshot_hashes.is_empty() { findings.push(check_note("unknown_lineage", name, "the model has no snapshot hashes")); }
        // Test the overlap - Purpose: Any shared snapshot makes it affected
        if model.snapshot_hashes.iter().any(|hash| affected.contains(hash)) {
            // Remember it - Purpose: For the report
            affected_models.insert(name.clone());
            // Require a retirement entry - Purpose: The record of what was done
            if !retired.contains(name) { findings.push(check_note("affected_model_not_retired", name, "no retirement entry names this model for this obligation")); }
            // Require it to be out of service - Purpose: The registry says whether it still serves
            if model.deployed { findings.push(check_note("affected_model_deployed", name, "the registry export says this model is still deployed")); }
        }
    }
    // Start the replacement list - Purpose: Only clean ones count
    let mut replacement_models = BTreeSet::new();
    // Loop over recorded replacements - Purpose: Each must be shown clean
    for name in named(EventType::ReplacementRecorded) {
        // Find it in the export - Purpose: And require known, unaffected lineage
        let clean = registry.models.iter().any(|model| &model.model_identifier == name && !model.snapshot_hashes.is_empty() && !model.snapshot_hashes.iter().any(|hash| affected.contains(hash)));
        // Sort it - Purpose: Clean or warned
        if clean { replacement_models.insert(name.clone()); } else { warnings.push(check_note("replacement_not_clean", name, "a recorded replacement is missing from the export, has unknown lineage, or used affected data")); }
    }
    // Require one clean replacement - Purpose: The obligation asks for a retrained model
    if replacement_models.is_empty() { findings.push(check_note("no_clean_replacement", &obligation.obligation_identifier, "no recorded replacement model is in the export with known, unaffected lineage")); }
    // Loop over affected hashes - Purpose: Warn about ones nothing used
    for hash in &affected {
        // Warn when unseen - Purpose: It may be a typing mistake
        if !registry.models.iter().any(|model| model.snapshot_hashes.contains(hash)) { warnings.push(check_note("affected_snapshot_unseen", hash, "no model in the export lists this snapshot; check the spelling")); }
    }
    // Warn when nothing is affected - Purpose: A pass then says very little
    if affected_models.is_empty() { warnings.push(check_note("no_affected_model", "", "no model in the export used affected data; models absent from the export cannot be seen")); }
    // Take the export date - Purpose: Validated to start with a date
    let export_date = registry.export_time.get(0..10).unwrap_or("");
    // Warn about an old export - Purpose: It may describe the time before the change
    if export_date < obligation.obligation_date.as_str() || events.iter().any(|event| event.event_type == EventType::RetirementRecorded && export_date < event.event_date.as_str()) { warnings.push(check_note("export_predates_event", "", "the registry export is older than the obligation or a retirement")); }
    // Sort the findings - Purpose: Deterministic output
    findings.sort();
    // Sort the warnings - Purpose: Deterministic output
    warnings.sort();
    // Build the report - Purpose: Verdict follows from findings alone
    CheckReport {
        // Set the format version - Purpose: Always 1
        schema_version: "1",
        // Set the program version - Purpose: From the package
        tool_version: env!("CARGO_PKG_VERSION"),
        // Set the obligation name - Purpose: Copied
        obligation_identifier: obligation.obligation_identifier.clone(),
        // Set the obligation date - Purpose: Copied
        obligation_date: obligation.obligation_date.clone(),
        // Set the export time - Purpose: Copied
        export_time: registry.export_time.clone(),
        // Set the verdict - Purpose: Any finding fails
        verdict: if findings.is_empty() { "passed" } else { "failed" },
        // Set the findings - Purpose: Sorted
        findings,
        // Set the warnings - Purpose: Sorted
        warnings,
        // Set the affected list - Purpose: Sorted by the set
        affected_models: affected_models.into_iter().collect(),
        // Set the replacement list - Purpose: Sorted by the set
        replacement_models: replacement_models.into_iter().collect(),
        // Set the chain summary - Purpose: What was read
        ledger: summary,
        // Set the statement - Purpose: Always the same
        statement: CHECK_STATEMENT,
    }
}

// Define a function called check_text with a report - Purpose: The same facts for a person
pub fn check_text(report: &CheckReport) -> String {
    // Start with the heading lines - Purpose: Quoted texts cannot fake extra lines because control characters are refused on input
    let mut text = format!("obligation: {}\nobligation date: {}\nregistry export time: {}\nverdict: {}\n", report.obligation_identifier, report.obligation_date, report.export_time, report.verdict);
    // Add each note - Purpose: Findings first
    for (kind, notes) in [("finding", &report.findings), ("warning", &report.warnings)] {
        // Add one line per note - Purpose: Code, subject and reason
        for note in notes { text.push_str(&format!("{kind}: {} {} - {}\n", note.code, note.subject, note.message)); }
    }
    // Add the model lists - Purpose: Who was affected and what replaced them
    text.push_str(&format!("affected models: {}\nclean replacements: {}\n", report.affected_models.join(", "), report.replacement_models.join(", ")));
    // Add the chain summary - Purpose: Head hash to keep elsewhere
    text.push_str(&format!("ledger intact: {}, entries: {}, head: {}\n{}\n", report.ledger.intact, report.ledger.entry_count, report.ledger.head_hash.as_deref().unwrap_or("none"), report.statement));
    // Return the text - Purpose: Complete
    text
}
