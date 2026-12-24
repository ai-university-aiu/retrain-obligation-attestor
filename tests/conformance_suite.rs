// Load the shared helpers - Purpose: Runner
mod support;
// Import the helpers - Purpose: Used here
use support::*;

// Mark a test - Purpose: Fixed cases
#[test]
// Define the test - Purpose: Every case folder gives its exact bytes and exit code
fn every_conformance_case_matches() {
    // Find the cases - Purpose: One folder each
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("conformance");
    // Count the cases - Purpose: Guard against an empty suite
    let mut count = 0;
    // Walk the folders - Purpose: Each is one case
    for entry in std::fs::read_dir(root).unwrap() {
        // Take the folder - Purpose: Case location
        let case = entry.unwrap().path();
        // Read the arguments - Purpose: One per line
        let text = std::fs::read_to_string(case.join("arguments.txt")).unwrap();
        // Split them - Purpose: Program arguments
        let arguments: Vec<&str> = text.lines().collect();
        // Run the program - Purpose: In the case folder
        let (code, out, _) = run(&case, &arguments);
        // Regenerate when asked - Purpose: Used only to create the expected files, which are then reviewed
        if std::env::var("UPDATE_CONFORMANCE").is_ok() { std::fs::write(case.join("expected_output.txt"), &out).unwrap(); std::fs::write(case.join("expected_exit_code.txt"), format!("{code}\n")).unwrap(); }
        // Compare the exit code - Purpose: Exact
        assert_eq!(format!("{code}\n"), std::fs::read_to_string(case.join("expected_exit_code.txt")).unwrap(), "{case:?}");
        // Compare the output - Purpose: Byte for byte
        assert_eq!(out, std::fs::read_to_string(case.join("expected_output.txt")).unwrap(), "{case:?}");
        // Count it - Purpose: One more
        count += 1;
    }
    // Expect the full set - Purpose: Five cases
    assert_eq!(count, 5);
}

// Mark a test - Purpose: Schemas
#[test]
// Define the test - Purpose: Inputs, ledger entries and reports satisfy the published schemas
fn published_schemas_accept_real_files() {
    // Start from a passing story - Purpose: Real files
    let folder = complete_story("schemas");
    // Define a helper - Purpose: Validate one document against one schema
    let validate = |name: &str, text: &str| {
        // Read the schema - Purpose: From the schemas folder
        let schema: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(format!("{}/schemas/{name}.schema.json", env!("CARGO_MANIFEST_DIR"))).unwrap()).unwrap();
        // Parse the document - Purpose: JSON
        let document: serde_json::Value = serde_json::from_str(text).unwrap();
        // It must be valid - Purpose: Schema and program agree
        assert!(jsonschema::is_valid(&schema, &document), "{name} {text}");
    };
    // Validate the obligation - Purpose: Input schema
    validate("obligation_file", &obligation_text());
    // Validate the registry - Purpose: Input schema
    validate("registry_export", &std::fs::read_to_string(folder.join("registry.json")).unwrap());
    // Validate each event kind - Purpose: Input schema
    for kind in ["obligation_recorded", "replacement_recorded", "retirement_recorded"] { validate("event_file", &event_text(kind, "m")); }
    // Validate each ledger line - Purpose: Output schema
    for line in std::fs::read_to_string(folder.join("ledger.jsonl")).unwrap().lines() { validate("ledger_entry", line); }
    // Validate the check report - Purpose: Output schema
    validate("check_report", &run(&folder, &CHECK).1);
    // Validate the chain report - Purpose: Output schema
    validate("chain_report", &run(&folder, &["verify_chain", "--ledger", "ledger.jsonl"]).1);
}
