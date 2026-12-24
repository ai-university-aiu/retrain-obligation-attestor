// Build only with the cloud feature - Purpose: The default build has no cloud code
#![cfg(feature = "cloud_storage")]
// Load the shared helpers - Purpose: File texts
mod support;
// Import the helpers - Purpose: Used here
use support::*;
// Import the address splitter and the writer - Purpose: Parts under test
use retrain_obligation_attestor::cloud_storage::{cloud_storage_read, cloud_storage_split, cloud_storage_write};
// Import the hash function - Purpose: Used to sign the Azure container request
use sha2::{Digest, Sha256};
// Import network and stream traits - Purpose: Plain web requests to the local emulators
use std::io::{Read, Write};
// Import base64 - Purpose: The Azure signature form
use base64::Engine;

// Define the constant AZURE_KEY - Purpose: The public development key of the Azurite emulator, published in Microsoft documentation and not a secret
const AZURE_KEY: &str = "Eby8vdM02xNOcqFlqUwJPLlmEtlCDXJ1OUzFT50uSRZ6IFsuFq2UVErCz4I6tq/K1SZFPTOtr/KBHBeksoGMGw==";

// Define a function called send with an address and request text - Purpose: Send one request and give the status line
fn send(address: &str, request: &str) -> String {
    // Connect - Purpose: Local only
    let mut stream = std::net::TcpStream::connect(address).unwrap_or_else(|_| panic!("no emulator answers at {address}"));
    // Send the request - Purpose: Whole text
    stream.write_all(request.as_bytes()).unwrap();
    // Start a buffer - Purpose: For the reply
    let mut reply = [0_u8; 64];
    // Read the first bytes - Purpose: The status line is enough
    let count = stream.read(&mut reply).unwrap();
    // Return the status text - Purpose: The caller checks it
    String::from_utf8_lossy(&reply[..count]).into_owned()
}

// Define a function called keyed_hash with a key and message - Purpose: The standard keyed SHA-256 construction
fn keyed_hash(key: &[u8], message: &[u8]) -> Vec<u8> {
    // Pad the key to one block - Purpose: The key is 64 bytes or shorter here
    let mut block = [0_u8; 64];
    // Copy the key - Purpose: Rest stays zero
    block[..key.len()].copy_from_slice(key);
    // Hash the inner part - Purpose: Key with the inner pad then the message
    let inner = Sha256::digest([block.map(|byte| byte ^ 0x36).as_slice(), message].concat());
    // Hash the outer part - Purpose: Key with the outer pad then the inner hash
    Sha256::digest([block.map(|byte| byte ^ 0x5c).as_slice(), &inner].concat()).to_vec()
}

// Define a function called create_azure_container with a name - Purpose: Azurite needs a signed request
fn create_azure_container(name: &str) {
    // Use a fixed date - Purpose: The emulator accepts it when the loose setting allows, so take the current one
    let date = String::from_utf8(std::process::Command::new("date").args(["-u", "+%a, %d %b %Y %H:%M:%S GMT"]).env("LC_ALL", "C").output().unwrap().stdout).unwrap().trim().to_string();
    // Build the text to sign - Purpose: The documented shared key form
    let text = format!("PUT\n\n\n\n\n\n\n\n\n\n\n\nx-ms-date:{date}\nx-ms-version:2021-08-06\n/devstoreaccount1/devstoreaccount1/{name}\nrestype:container");
    // Decode the key - Purpose: Base64
    let key = base64::engine::general_purpose::STANDARD.decode(AZURE_KEY).unwrap();
    // Sign the text - Purpose: Keyed hash then base64
    let signature = base64::engine::general_purpose::STANDARD.encode(keyed_hash(&key, text.as_bytes()));
    // Send the request - Purpose: Create the container
    let status = send("127.0.0.1:10000", &format!("PUT /devstoreaccount1/{name}?restype=container HTTP/1.1\r\nHost: 127.0.0.1:10000\r\nx-ms-date: {date}\r\nx-ms-version: 2021-08-06\r\nAuthorization: SharedKey devstoreaccount1:{signature}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"));
    // Require success - Purpose: Or an existing container
    assert!(status.contains("201") || status.contains("409"), "{status}");
}

// Define a function called story with a base address - Purpose: Record, check and verify through the real program against one emulator
fn story(base: &str) {
    // Make a scratch folder - Purpose: For the local input files
    let folder = scratch(&format!("cloud_{}", &base[..2]));
    // Write the obligation - Purpose: Local input
    std::fs::write(folder.join("erasure.json"), obligation_text()).unwrap();
    // Write the registry - Purpose: Local input
    std::fs::write(folder.join("registry.json"), registry_text(&[model_text("old_model", OLD, false), model_text("new_model", NEW, true)])).unwrap();
    // Name the cloud ledger - Purpose: Unique to this run
    let ledger = format!("{base}/ledger.jsonl");
    // Record three events - Purpose: The first creates and the rest update
    for (kind, model) in [("obligation_recorded", ""), ("replacement_recorded", "new_model"), ("retirement_recorded", "old_model")] {
        // Write the event - Purpose: Local input
        std::fs::write(folder.join("event.json"), event_text(kind, model)).unwrap();
        // Record it - Purpose: To the cloud ledger
        let (code, _, message) = run(&folder, &["record", "--ledger", &ledger, "--event", "event.json"]);
        // Require success - Purpose: Show the reason otherwise
        assert_eq!(code, 0, "{message}");
    }
    // Check against the cloud ledger - Purpose: All gates pass
    let (code, out, message) = run(&folder, &["check", "--obligation", "erasure.json", "--registry", "registry.json", "--ledger", &ledger]);
    // Require a pass - Purpose: Three entries
    assert!(code == 0 && out.contains("\"entry_count\": 3"), "{out}{message}");
    // Read the object directly - Purpose: Keep its version
    let first = cloud_storage_read(&ledger, 1_000_000).unwrap().unwrap();
    // Overwrite once with that version - Purpose: Accepted
    cloud_storage_write(&ledger, &first.bytes, Some(&first)).unwrap();
    // Change the object - Purpose: A different size gives a new entity tag
    let second = cloud_storage_read(&ledger, 1_000_000).unwrap().unwrap();
    // Write new content - Purpose: Accepted
    cloud_storage_write(&ledger, b"changed\n", Some(&second)).unwrap();
    // A stale version is refused - Purpose: Another writer is never overwritten
    assert!(cloud_storage_write(&ledger, b"stale\n", Some(&second)).is_err());
    // Creating over an existing object is refused - Purpose: Never overwrite blindly
    assert!(cloud_storage_write(&ledger, b"new\n", None).is_err());
    // A small limit is enforced - Purpose: Exit code 2
    assert_eq!(cloud_storage_read(&ledger, 2).err().unwrap().code, 2);
    // A missing object is none - Purpose: Not an error
    assert!(cloud_storage_read(&format!("{base}/absent"), 10).unwrap().is_none());
}

// Mark a test - Purpose: Address forms
#[test]
// Define the test - Purpose: The three forms split and odd ones are refused
fn addresses_are_split() {
    // Check the Azure long form - Purpose: Container, account and key
    assert_eq!(cloud_storage_split("abfss://box@acct.dfs.core.windows.net/a/b"), Some(("abfss", "box", "acct", "a/b")));
    // Check the short forms - Purpose: No account
    assert_eq!(cloud_storage_split("gs://box/key"), Some(("gs", "box", "", "key")));
    // Refuse odd forms - Purpose: Dotted, empty and unknown
    for bad in ["s3://box/a/../b", "s3://box", "s3:///key", "ftp://box/key", "s3://user@box/key", "gs://box/a//b"] { assert_eq!(cloud_storage_split(bad), None, "{bad}"); }
}

// Mark a test - Purpose: Emulators
#[test]
// Define the test - Purpose: Runs only when EMULATOR_TESTS is 1 and never contacts a real cloud
fn emulators_work() {
    // Skip unless asked - Purpose: A plain test run uses no network
    if std::env::var("EMULATOR_TESTS").as_deref() != Ok("1") { eprintln!("skipped: set EMULATOR_TESTS=1"); return; }
    // Set dummy settings pointing at the local emulators - Purpose: Only this test reads or writes the environment in this process
    for (name, value) in [("AWS_ENDPOINT", "http://127.0.0.1:5001"), ("AWS_ALLOW_HTTP", "true"), ("AWS_REGION", "us-east-1"), ("AWS_ACCESS_KEY_ID", "dummy"), ("AWS_SECRET_ACCESS_KEY", "dummy"), ("AZURE_STORAGE_USE_EMULATOR", "true"), ("STORAGE_EMULATOR_HOST", "127.0.0.1:4443")] {
        // Set one setting - Purpose: Unsafe only if other threads read it, and none do here
        unsafe { std::env::set_var(name, value) };
    }
    // Name the bucket - Purpose: Unique to this tool and run
    let bucket = format!("retrain-obligation-attestor-{}", std::process::id());
    // Create the Amazon bucket - Purpose: The moto emulator accepts it unsigned
    assert!(send("127.0.0.1:5001", &format!("PUT /{bucket} HTTP/1.1\r\nHost: 127.0.0.1:5001\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")).contains("200"));
    // Run the story on Amazon - Purpose: Full write and read
    story(&format!("s3://{bucket}"));
    // Create the Azure container - Purpose: Signed
    create_azure_container(&bucket);
    // Run the story on Azure - Purpose: Full write and read
    story(&format!("abfss://{bucket}"));
    // Create the Google bucket - Purpose: JSON interface of fake-gcs-server
    let body = format!("{{\"name\":\"{bucket}\"}}");
    // Send it - Purpose: Local only
    assert!(send("127.0.0.1:4443", &format!("POST /storage/v1/b?project=local HTTP/1.1\r\nHost: 127.0.0.1:4443\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())).contains("200"));
    // Build a local ledger - Purpose: Google writes cannot be tested on this emulator
    let folder = complete_story("cloud_google");
    // Upload the ledger through the emulator interface - Purpose: Not through the adapter
    let ledger = std::fs::read_to_string(folder.join("ledger.jsonl")).unwrap();
    // Send it - Purpose: Simple media upload
    assert!(send("127.0.0.1:4443", &format!("POST /upload/storage/v1/b/{bucket}/o?uploadType=media&name=ledger.jsonl HTTP/1.1\r\nHost: 127.0.0.1:4443\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{ledger}", ledger.len())).contains("200"));
    // Check reading through the Google adapter - Purpose: All gates pass
    let (code, out, message) = run(&folder, &["check", "--obligation", "erasure.json", "--registry", "registry.json", "--ledger", &format!("gs://{bucket}/ledger.jsonl")]);
    // Require a pass - Purpose: Reading works
    assert_eq!(code, 0, "{out}{message}");
}
