//! Command-line behaviour that needs no database.

#![cfg(feature = "cli")]

use std::process::Command;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_cubrid-schema"))
}

#[test]
fn capture_without_connection_string_is_an_input_error() {
    let out = bin()
        .args(["capture", "--dsn-env", "CUBRID_SCHEMA_TEST_UNSET_VARIABLE"])
        .env_remove("CUBRID_SCHEMA_TEST_UNSET_VARIABLE")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty(), "nothing on stdout on failure");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("CUBRID_SCHEMA_TEST_UNSET_VARIABLE is not set"),
        "{stderr}"
    );
}

#[test]
fn connection_failure_does_not_print_the_password() {
    let out = bin()
        .args(["capture", "--dsn-env", "CUBRID_SCHEMA_TEST_BAD"])
        // Port 9 (discard) is closed on CI runners; the connect fails fast.
        .env(
            "CUBRID_SCHEMA_TEST_BAD",
            "cubrid://bob:s3cret-pw@127.0.0.1:9/testdb",
        )
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!stderr.contains("s3cret-pw"), "{stderr}");
    assert!(stderr.contains("could not connect"), "{stderr}");
}
