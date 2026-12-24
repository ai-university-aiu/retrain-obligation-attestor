// Import the command runner - Purpose: All behaviour lives in the library
use retrain_obligation_attestor::command_line::command_line_execute;
// Import the default storage - Purpose: Local files and, when built, cloud addresses
use retrain_obligation_attestor::storage::StorageRouter;
// Import the writer trait - Purpose: Print without panicking on a closed pipe
use std::io::Write;

// Define the entry point - Purpose: Run one command and exit with its code
fn main() {
    // Silence the default panic text - Purpose: A failure is reported in one plain line below
    std::panic::set_hook(Box::new(|_| {}));
    // Run inside a guard - Purpose: A programming fault must give exit code 4
    let result = std::panic::catch_unwind(|| {
        // Collect the arguments - Purpose: Text that is not valid Unicode is replaced and then refused as unreadable
        let arguments: Vec<String> = std::env::args_os().skip(1).map(|item| item.to_string_lossy().into_owned()).collect();
        // Execute the command - Purpose: Against real storage
        command_line_execute(&arguments, &StorageRouter)
    });
    // Choose the code by result - Purpose: Normal or internal error
    let code = match result {
        // Handle a normal outcome - Purpose: Print both streams
        Ok(outcome) => {
            // Write standard output - Purpose: A write failure means the report was lost
            let written = std::io::stdout().write_all(outcome.output.as_bytes()).and_then(|_| std::io::stdout().flush());
            // Write the messages - Purpose: Best effort
            let _ = std::io::stderr().write_all(outcome.message.as_bytes());
            // Choose the final code - Purpose: A lost report is an internal error
            if written.is_ok() { outcome.code } else { 4 }
        }
        // Handle a fault - Purpose: Say so plainly
        Err(_) => {
            // Report it - Purpose: Best effort
            let _ = writeln!(std::io::stderr(), "internal error");
            // Give the internal error code - Purpose: Part of the exit code contract
            4
        }
    };
    // Leave with the code - Purpose: Scripts read it
    std::process::exit(code);
}
