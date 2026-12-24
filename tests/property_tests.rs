// Load the shared helpers - Purpose: Story builders
mod support;
// Import the helpers - Purpose: Used here
use support::*;
// Import the chain verifier - Purpose: The part under test
use retrain_obligation_attestor::ledger::ledger_verify;
// Import the property tools - Purpose: Generate many inputs
use proptest::prelude::*;

// Define a function called good_ledger - Purpose: The three entry ledger of the story
fn good_ledger() -> Vec<u8> {
    // Build once - Purpose: Reuse across cases
    static LEDGER: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    // Return a copy - Purpose: Each case damages its own
    LEDGER.get_or_init(|| std::fs::read(complete_story("property").join("ledger.jsonl")).unwrap()).clone()
}

// Generate the property tests - Purpose: Run many cases
proptest! {
    // Mark a test - Purpose: Any byte change
    #[test]
    // Define the property - Purpose: Changing any one byte breaks the chain
    fn any_changed_byte_is_noticed(position in any::<prop::sample::Index>(), value in any::<u8>()) {
        // Take a good ledger - Purpose: Then damage one byte
        let mut bytes = good_ledger();
        // Choose the position - Purpose: Inside the file
        let at = position.index(bytes.len());
        // Skip no change - Purpose: The byte must differ
        prop_assume!(bytes[at] != value);
        // Change it - Purpose: One byte
        bytes[at] = value;
        // It must be refused - Purpose: Broken
        prop_assert!(ledger_verify(&bytes).is_err());
    }

    // Mark a test - Purpose: Arbitrary bytes
    #[test]
    // Define the property - Purpose: Arbitrary input never panics
    fn arbitrary_bytes_never_panic(bytes in proptest::collection::vec(any::<u8>(), 0..400)) {
        // Only the absence of a panic matters - Purpose: Either answer is fine
        let _ = ledger_verify(&bytes);
    }
}
