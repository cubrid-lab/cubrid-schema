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

fn write_snapshot(
    dir: &std::path::Path,
    name: &str,
    snapshot: &cubrid_schema::snapshot::Snapshot,
) -> std::path::PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, snapshot.to_json()).unwrap();
    path
}

fn temp_dir(test: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("cubrid-schema-{test}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

mod support;

#[test]
fn diff_exit_codes_distinguish_drift_from_unreadable_files() {
    use cubrid_schema::catalog::{capture, CaptureOptions};
    use cubrid_schema::snapshot::Snapshot;
    let dir = temp_dir("diff");
    let base = Snapshot::from_capture(
        capture(
            &mut support::RecordedSource::new("cubrid-11.4.7", "alice"),
            &CaptureOptions::owners(["alice"]),
        )
        .unwrap(),
        "2026-12-22T00:00:00Z",
    );
    let same = write_snapshot(&dir, "same.json", &base);
    let before = write_snapshot(&dir, "before.json", &base);
    let mut dropped = base.clone();
    dropped.tables.retain(|t| t.name.name != "order item");
    let drift = write_snapshot(&dir, "drift.json", &dropped);
    let bob = Snapshot::from_capture(
        capture(
            &mut support::RecordedSource::new("cubrid-11.4.7", "bob"),
            &CaptureOptions::owners(["alice"]),
        )
        .unwrap(),
        "2026-12-22T00:00:00Z",
    );
    let partial = write_snapshot(&dir, "partial.json", &bob);
    let garbage = dir.join("garbage.json");
    std::fs::write(&garbage, "{ not json").unwrap();
    let mut future: serde_json::Value = serde_json::from_str(&base.to_json()).unwrap();
    future["format_version"] = serde_json::json!(99);
    let future_path = dir.join("future.json");
    std::fs::write(&future_path, future.to_string()).unwrap();
    let missing = dir.join("missing.json");

    let run = |a: &std::path::Path, b: &std::path::Path| {
        let out = bin().arg("diff").arg(a).arg(b).output().unwrap();
        (
            out.status.code(),
            String::from_utf8_lossy(&out.stdout).to_string(),
            String::from_utf8_lossy(&out.stderr).to_string(),
        )
    };

    let (code, stdout, _) = run(&before, &same);
    assert_eq!(code, Some(0));
    let report: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(report["outcome"], "equivalent");

    let (code, stdout, _) = run(&before, &drift);
    assert_eq!(code, Some(1));
    let report: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(report["changes"][0]["kind"], "removed");

    let (code, _, stderr) = run(&before, &partial);
    assert_eq!(code, Some(3), "{stderr}");

    for (path, needle) in [
        (&garbage, "not a valid snapshot"),
        (&future_path, "format version 99 is not supported"),
        (&missing, "cannot read"),
    ] {
        let (code, stdout, stderr) = run(&before, path);
        assert_eq!(code, Some(2), "{}", path.display());
        assert!(stdout.is_empty());
        assert!(stderr.contains(needle), "{stderr}");
    }

    let out = bin()
        .args(["diff", "--format", "text"])
        .arg(&before)
        .arg(&drift)
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "removed tables/ALICE.order item\n"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn ddl_exit_code_reflects_partial_output_and_never_needs_a_connection() {
    use cubrid_schema::catalog::{capture, CaptureOptions};
    use cubrid_schema::snapshot::Snapshot;
    let dir = temp_dir("ddl");
    let mut snap = Snapshot::from_capture(
        capture(
            &mut support::RecordedSource::new("cubrid-11.4.7", "dba"),
            &CaptureOptions::owners(["alice"]),
        )
        .unwrap(),
        "2026-12-22T00:00:00Z",
    );
    let partial = write_snapshot(&dir, "partial.json", &snap);
    snap.tables.retain(|t| t.name.name == "order item");
    snap.views.clear();
    snap.serials.clear();
    let complete = write_snapshot(&dir, "complete.json", &snap);

    let run = |path: &std::path::Path, format: &str| {
        bin()
            .args(["ddl", "--format", format])
            .arg(path)
            .env_remove("CUBRID_SCHEMA_DSN")
            .output()
            .unwrap()
    };
    let out = run(&complete, "sql");
    assert_eq!(out.status.code(), Some(0));
    let sql = String::from_utf8_lossy(&out.stdout);
    assert!(sql.contains("CREATE TABLE [alice].[order item]"), "{sql}");
    assert!(!sql.contains("cubrid-schema:warning"));

    let out = run(&partial, "json");
    assert_eq!(out.status.code(), Some(3));
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["format"], "cubrid-schema.ddl");
    assert_eq!(json["complete"], false);
    assert!(!json["warnings"].as_array().unwrap().is_empty());
    assert!(String::from_utf8_lossy(&out.stderr).contains("unsupported_index_expression"));
    std::fs::remove_dir_all(&dir).ok();
}
