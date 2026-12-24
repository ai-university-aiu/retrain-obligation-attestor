// Load the shared helpers - Purpose: Scratch folders and file texts
mod support;
// Import the helpers - Purpose: Used by every test
use support::*;

// Mark a test - Purpose: The whole story passes
#[test]
// Define the test - Purpose: A retired and replaced model gives exit 0
fn complete_story_passes() {
    // Build the folder - Purpose: All gates satisfied
    let folder = complete_story("complete");
    // Run check - Purpose: Real program
    let (code, out, _) = run(&folder, &CHECK);
    // Expect success - Purpose: Exit 0 and verdict passed
    assert_eq!(code, 0, "{out}");
    // Check the verdict - Purpose: Read from the report
    assert!(out.contains("\"verdict\": \"passed\""));
    // Check the statement - Purpose: No false comfort
    assert!(out.contains("not proof of erasure"));
    // Check the export time - Purpose: Staleness is visible
    assert!(out.contains("2026-05-01T00:00:00Z"));
}

// Mark a test - Purpose: The forgotten service
#[test]
// Define the test - Purpose: A deployed old model with no retirement fails twice
fn forgotten_model_is_found() {
    // Make the folder - Purpose: Start empty
    let folder = scratch("forgotten");
    // Write the obligation - Purpose: Input one
    std::fs::write(folder.join("erasure.json"), obligation_text()).unwrap();
    // Write the registry - Purpose: The old model still serves
    std::fs::write(folder.join("registry.json"), registry_text(&[model_text("old_model", OLD, true), model_text("new_model", NEW, true)])).unwrap();
    // Record the obligation only - Purpose: Nothing retired
    record(&folder, "obligation_recorded", "");
    // Run check - Purpose: Real program
    let (code, out, _) = run(&folder, &CHECK);
    // Expect a finding - Purpose: Exit 1
    assert_eq!(code, 1);
    // Check every expected code - Purpose: Each failed gate is named
    for expected in ["affected_model_not_retired", "affected_model_deployed", "no_clean_replacement"] { assert!(out.contains(expected), "{expected} {out}"); }
}

// Mark a test - Purpose: Other gates
#[test]
// Define the test - Purpose: Unknown lineage, unrecorded and changed obligations fail
fn other_gates_fail_closed() {
    // Start from a passing story - Purpose: Change one thing at a time
    let folder = complete_story("gates");
    // Write a registry with an unknown model - Purpose: No snapshot hashes
    std::fs::write(folder.join("registry.json"), registry_text(&[model_text("old_model", OLD, false), model_text("new_model", NEW, true), model_text("mystery", "", false)])).unwrap();
    // Expect unknown lineage - Purpose: It fails the check
    let (code, out, _) = run(&folder, &CHECK);
    // Assert it - Purpose: Code and finding
    assert!(code == 1 && out.contains("unknown_lineage"));
    // Change the obligation file - Purpose: A hash is swapped after recording
    std::fs::write(folder.join("erasure.json"), obligation_text().replace(OLD, "sha256:cccccccc")).unwrap();
    // Run again - Purpose: The ledger remembers
    let (code, out, _) = run(&folder, &CHECK);
    // Assert it - Purpose: Difference found and the unseen hash warned
    assert!(code == 1 && out.contains("obligation_differs_from_ledger") && out.contains("affected_snapshot_unseen"), "{out}");
    // Rename the obligation - Purpose: It is now unrecorded
    std::fs::write(folder.join("erasure.json"), obligation_text().replace("erasure_one", "erasure_two")).unwrap();
    // Expect not recorded - Purpose: The ledger has no entry for it
    assert!(run(&folder, &CHECK).1.contains("obligation_not_recorded"));
}

// Mark a test - Purpose: Replacement rules
#[test]
// Define the test - Purpose: A replacement trained on affected data does not count
fn affected_replacement_does_not_count() {
    // Start from a passing story - Purpose: Then poison the replacement
    let folder = complete_story("poisoned");
    // Write the registry - Purpose: The new model used the old snapshot
    std::fs::write(folder.join("registry.json"), registry_text(&[model_text("old_model", OLD, false), model_text("new_model", OLD, false)])).unwrap();
    // Run check - Purpose: Real program
    let (code, out, _) = run(&folder, &CHECK);
    // Assert it - Purpose: No clean replacement
    assert!(code == 1 && out.contains("no_clean_replacement") && out.contains("replacement_not_clean"));
}

// Mark a test - Purpose: Rules of record
#[test]
// Define the test - Purpose: Unrecorded obligation, repeats and second obligations are refused and the ledger is unchanged
fn record_rules_are_enforced() {
    // Make the folder - Purpose: Empty ledger
    let folder = scratch("rules");
    // A retirement before the obligation - Purpose: Refused
    assert_eq!(record(&folder, "retirement_recorded", "old_model").0, 1);
    // Nothing was written - Purpose: A refused record leaves no file
    assert!(!folder.join("ledger.jsonl").exists());
    // Record the obligation - Purpose: Accepted
    assert_eq!(record(&folder, "obligation_recorded", "").0, 0);
    // Keep the bytes - Purpose: To compare
    let before = std::fs::read(folder.join("ledger.jsonl")).unwrap();
    // A second obligation - Purpose: Refused
    assert_eq!(record(&folder, "obligation_recorded", "").0, 1);
    // A retirement twice - Purpose: Second one refused
    assert_eq!(record(&folder, "retirement_recorded", "old_model").0, 0);
    // Repeat it - Purpose: Refused
    assert_eq!(record(&folder, "retirement_recorded", "old_model").0, 1);
    // Old bytes are a prefix - Purpose: Entries are only added
    assert!(std::fs::read(folder.join("ledger.jsonl")).unwrap().starts_with(&before));
    // No lock or temporary file remains - Purpose: Clean folder
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 2);
}

// Mark a test - Purpose: Tampering
#[test]
// Define the test - Purpose: Edited, truncated and reordered ledgers are caught
fn tampering_is_caught() {
    // Start from a passing story - Purpose: Three entries
    let folder = complete_story("tamper");
    // Verify first - Purpose: The chain is good
    let (code, out, _) = run(&folder, &["verify_chain", "--ledger", "ledger.jsonl"]);
    // Assert good - Purpose: Exit 0 and three entries
    assert!(code == 0 && out.contains("\"entry_count\": 3"), "{out}");
    // Read the head hash - Purpose: To detect truncation later
    let head = serde_json::from_str::<serde_json::Value>(&out).unwrap()["head_hash"].as_str().unwrap().to_string();
    // Read the ledger - Purpose: To damage it
    let text = std::fs::read_to_string(folder.join("ledger.jsonl")).unwrap();
    // Edit a subject - Purpose: A different model name
    std::fs::write(folder.join("ledger.jsonl"), text.replace("old_model", "odd_model")).unwrap();
    // Verify fails - Purpose: Exit 1
    assert_eq!(run(&folder, &["verify_chain", "--ledger", "ledger.jsonl"]).0, 1);
    // Check also fails - Purpose: Chain finding
    assert!(run(&folder, &CHECK).1.contains("ledger_chain_broken"));
    // Record also refuses - Purpose: A broken chain is never extended
    assert_eq!(record(&folder, "retirement_recorded", "another_model").0, 1);
    // Drop the last line - Purpose: Truncation keeps a valid chain
    let shorter: String = text.lines().take(2).map(|line| format!("{line}\n")).collect();
    // Write it - Purpose: Two entries
    std::fs::write(folder.join("ledger.jsonl"), shorter).unwrap();
    // Plain verify passes - Purpose: The known limit
    assert_eq!(run(&folder, &["verify_chain", "--ledger", "ledger.jsonl"]).0, 0);
    // The expected head catches it - Purpose: Exit 1
    assert_eq!(run(&folder, &["verify_chain", "--ledger", "ledger.jsonl", "--expected_head", &head]).0, 1);
    // Check takes it too - Purpose: Named finding
    assert!(run(&folder, &[&CHECK[..], &["--expected_head", &head]].concat()).1.contains("expected_head_mismatch"));
    // Remove the final line break - Purpose: A partial write
    std::fs::write(folder.join("ledger.jsonl"), text.trim_end()).unwrap();
    // It is broken - Purpose: Exit 1
    assert_eq!(run(&folder, &["verify_chain", "--ledger", "ledger.jsonl"]).0, 1);
}

// Mark a test - Purpose: Exit codes for bad inputs
#[test]
// Define the test - Purpose: Schema errors give 2 and unreadable inputs give 3
fn bad_inputs_have_the_right_codes() {
    // Start from a passing story - Purpose: Then break inputs
    let folder = complete_story("bad");
    // Keep a good registry - Purpose: Restore it between cases
    let good = std::fs::read_to_string(folder.join("registry.json")).unwrap();
    // Try each broken registry - Purpose: All are schema errors
    for broken in [
        // A repeated key - Purpose: Refused
        good.replace("\"deployed\":true", "\"deployed\":true,\"deployed\":false"),
        // An unknown field - Purpose: Refused
        good.replace("\"status\"", "\"extra\":1,\"status\""),
        // A missing deployed flag - Purpose: Refused
        good.replace(",\"deployed\":true", ""),
        // A badly spelled hash - Purpose: Upper case would hide a match
        good.replace(OLD, "SHA256:AAAAAAAA"),
        // A repeated model - Purpose: Two answers for one name
        good.replace("new_model", "old_model"),
        // Not JSON - Purpose: Refused
        "nonsense".to_string(),
        // Too large - Purpose: Over the size limit
        format!("{good}{}", " ".repeat(16_777_217)),
    // Run each broken registry - Purpose: Every one must be refused
    ] {
        // Write it - Purpose: Replace the registry
        std::fs::write(folder.join("registry.json"), &broken).unwrap();
        // Expect exit 2 - Purpose: Schema error
        assert_eq!(run(&folder, &CHECK).0, 2, "{}", &broken[..broken.len().min(300)]);
    }
    // Restore the registry - Purpose: Next cases
    std::fs::write(folder.join("registry.json"), good).unwrap();
    // A missing ledger - Purpose: Unreadable
    assert_eq!(run(&folder, &["verify_chain", "--ledger", "absent.jsonl"]).0, 3);
    // A directory as input - Purpose: Unreadable
    assert_eq!(run(&folder, &["verify_chain", "--ledger", "."]).0, 3);
    // A wrong command - Purpose: Configuration error
    assert_eq!(run(&folder, &["delete_everything"]).0, 2);
    // Help - Purpose: Success
    assert_eq!(run(&folder, &["--help"]).0, 0);
    // An impossible date - Purpose: Schema error
    std::fs::write(folder.join("erasure.json"), obligation_text().replace("2026-03-01", "2026-02-30")).unwrap();
    // Expect exit 2 - Purpose: Schema error
    assert_eq!(run(&folder, &CHECK).0, 2);
}

// Mark a test - Purpose: Text output and determinism
#[test]
// Define the test - Purpose: Text output names the verdict and two runs agree
fn text_output_and_determinism() {
    // Start from a passing story - Purpose: All good
    let folder = complete_story("text");
    // Run text output - Purpose: Real program
    let (code, out, _) = run(&folder, &[&CHECK[..], &["--output_format", "text"]].concat());
    // Assert it - Purpose: Verdict and statement
    assert!(code == 0 && out.contains("verdict: passed") && out.contains("not proof of erasure"), "{out}");
    // Two JSON runs agree - Purpose: Deterministic
    assert_eq!(run(&folder, &CHECK), run(&folder, &CHECK));
}

// Mark a test - Purpose: Warnings
#[test]
// Define the test - Purpose: No affected model and an early export are warned and do not fail alone
fn warnings_do_not_fail() {
    // Start from a passing story - Purpose: Then change the export
    let folder = complete_story("warnings");
    // Drop the old model and date the export early - Purpose: Two warnings
    std::fs::write(folder.join("registry.json"), registry_text(&[model_text("new_model", NEW, true)]).replace("2026-05-01", "2026-02-01")).unwrap();
    // Run check - Purpose: Real program
    let (code, out, _) = run(&folder, &CHECK);
    // Assert it - Purpose: Passes with warnings
    assert!(code == 0 && out.contains("no_affected_model") && out.contains("export_predates_event"), "{out}");
}
