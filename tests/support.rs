// Allow unused helpers - Purpose: Each test file uses only some of them
#![allow(dead_code)]
// Import the process runner - Purpose: Run the built program
use std::process::Command;
// Import path types - Purpose: Name scratch files
use std::path::PathBuf;

// Define the constant OLD - Purpose: The snapshot that had to be removed
pub const OLD: &str = "sha256:aaaaaaaa";
// Define the constant NEW - Purpose: A clean snapshot
pub const NEW: &str = "sha256:bbbbbbbb";

// Define a function called scratch with parameter name - Purpose: Give each test its own empty folder
pub fn scratch(name: &str) -> PathBuf {
    // Build the folder path - Purpose: Unique for this process and test
    let folder = std::env::temp_dir().join(format!("retrain_obligation_attestor_{}_{name}", std::process::id()));
    // Remove any leftover - Purpose: Start empty
    let _ = std::fs::remove_dir_all(&folder);
    // Create the folder - Purpose: Tests write into it
    std::fs::create_dir_all(&folder).unwrap();
    // Return the folder - Purpose: The caller writes files there
    folder
}

// Define a function called run with arguments - Purpose: Run the real program and capture the code and both streams
pub fn run(folder: &std::path::Path, arguments: &[&str]) -> (i32, String, String) {
    // Start the program in the folder - Purpose: Relative file names keep reports identical on every machine
    let output = Command::new(env!("CARGO_BIN_EXE_retrain_obligation_attestor")).args(arguments).current_dir(folder).output().unwrap();
    // Return code and texts - Purpose: Tests assert on them
    (output.status.code().unwrap(), String::from_utf8(output.stdout).unwrap(), String::from_utf8(output.stderr).unwrap())
}

// Define a function called obligation_text - Purpose: The standard obligation file
pub fn obligation_text() -> String {
    // Return the JSON - Purpose: One affected snapshot
    format!(r#"{{"schema_version":"1","obligation_identifier":"erasure_one","affected_snapshot_hashes":["{OLD}"],"obligation_date":"2026-03-01"}}"#)
}

// Define a function called model_text - Purpose: One registry model
pub fn model_text(name: &str, snapshot: &str, deployed: bool) -> String {
    // Return the JSON - Purpose: An empty snapshot text means unknown lineage
    let list = if snapshot.is_empty() { String::new() } else { format!("\"{snapshot}\"") };
    // Return the model object - Purpose: Join the parts
    format!(r#"{{"model_identifier":"{name}","snapshot_hashes":[{list}],"status":"registered","deployed":{deployed}}}"#)
}

// Define a function called registry_text with models - Purpose: A registry export
pub fn registry_text(models: &[String]) -> String {
    // Return the JSON - Purpose: Fixed export time
    format!(r#"{{"schema_version":"1","export_time":"2026-05-01T00:00:00Z","models":[{}]}}"#, models.join(","))
}

// Define a function called event_text - Purpose: One ledger event file
pub fn event_text(kind: &str, model: &str) -> String {
    // Choose the extra field - Purpose: The obligation event lists snapshots and the others name a model
    let extra = if kind == "obligation_recorded" { format!(r#""affected_snapshot_hashes":["{OLD}"]"#) } else { format!(r#""model_identifier":"{model}""#) };
    // Choose the date - Purpose: The obligation event carries the obligation date
    let date = if kind == "obligation_recorded" { "2026-03-01" } else { "2026-04-01" };
    // Return the JSON - Purpose: Join the parts
    format!(r#"{{"schema_version":"1","event_type":"{kind}","obligation_identifier":"erasure_one","event_date":"{date}",{extra}}}"#)
}

// Define a function called record - Purpose: Write an event file and record it
pub fn record(folder: &std::path::Path, kind: &str, model: &str) -> (i32, String, String) {
    // Write the event - Purpose: The program reads it from disk
    std::fs::write(folder.join("event.json"), event_text(kind, model)).unwrap();
    // Run the record command - Purpose: Return its outcome
    run(folder, &["record", "--ledger", "ledger.jsonl", "--event", "event.json"])
}

// Define a function called complete_story - Purpose: A folder where every gate passes
pub fn complete_story(name: &str) -> PathBuf {
    // Make the folder - Purpose: Start empty
    let folder = scratch(name);
    // Write the obligation - Purpose: Input one
    std::fs::write(folder.join("erasure.json"), obligation_text()).unwrap();
    // Write the registry - Purpose: Old model undeployed, new model clean and serving
    std::fs::write(folder.join("registry.json"), registry_text(&[model_text("old_model", OLD, false), model_text("new_model", NEW, true)])).unwrap();
    // Record the three events - Purpose: Obligation, replacement, retirement
    for (kind, model) in [("obligation_recorded", ""), ("replacement_recorded", "new_model"), ("retirement_recorded", "old_model")] {
        // Each record must succeed - Purpose: The story depends on it
        assert_eq!(record(&folder, kind, model).0, 0);
    }
    // Return the folder - Purpose: Ready to check
    folder
}

// Define the constant CHECK - Purpose: The standard check arguments
pub const CHECK: [&str; 7] = ["check", "--obligation", "erasure.json", "--registry", "registry.json", "--ledger", "ledger.jsonl"];
