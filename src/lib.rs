// Declare the check module - Purpose: The gates and the report
pub mod check;
// Include the cloud module only with its feature - Purpose: The default build has no cloud code
#[cfg(feature = "cloud_storage")]
// Declare the cloud storage module - Purpose: Google, Amazon and Microsoft Azure adapters
pub mod cloud_storage;
// Declare the command line module - Purpose: Arguments and exit codes
pub mod command_line;
// Declare the input files module - Purpose: Typed inputs and their rules
pub mod input_files;
// Declare the ledger module - Purpose: The hash chain
pub mod ledger;
// Declare the storage module - Purpose: The only door to files
pub mod storage;
// Declare the strict JSON module - Purpose: Refuse repeated keys
pub mod strict_json;
