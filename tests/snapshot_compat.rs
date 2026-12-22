//! Snapshots written by earlier builds must stay readable.
//!
//! `tests/fixtures/snapshots/v1` holds format-version-1 files written by
//! cubrid-schema 0.0.0 from the recorded CUBRID 11.4.7 rows. Never rewrite
//! them; add a new directory when the format changes.

mod support;

use cubrid_schema::catalog::{capture, CaptureOptions};
use cubrid_schema::diff::{diff, ChangeKind, Outcome};
use cubrid_schema::snapshot::Snapshot;
use std::path::Path;

fn fixture(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/snapshots/v1")
        .join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

#[test]
fn version_1_snapshots_are_read_and_compared() {
    let owner = Snapshot::from_json(&fixture("owner-alice.json")).expect("owner snapshot");
    let reader = Snapshot::from_json(&fixture("reader-bob.json")).expect("reader snapshot");
    assert_eq!(owner.capture.tool_version, "0.0.0");
    assert_eq!(owner.capture.server_version.as_deref(), Some("11.4.7.1995"));
    let report = diff(&owner, &reader);
    assert_eq!(report.outcome, Outcome::Indeterminate);
    assert_eq!(report.count(ChangeKind::Removed), 0);
    assert_eq!(report.count(ChangeKind::Indeterminate), 2);
}

#[test]
fn a_current_capture_is_equivalent_to_the_stored_version_1_snapshot() {
    let stored = Snapshot::from_json(&fixture("owner-alice.json")).unwrap();
    let current = Snapshot::from_capture(
        capture(
            &mut support::RecordedSource::new("cubrid-11.4.7", "alice"),
            &CaptureOptions::owners(["alice"]),
        )
        .unwrap(),
        "2026-12-22T00:00:00Z",
    );
    assert!(
        stored.equivalent(&current),
        "a change to capture or the model altered what a v1 snapshot means; \
         bump FORMAT_VERSION or keep the old meaning"
    );
}
