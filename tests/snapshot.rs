//! Snapshot envelope: stable output, equivalence, versioning and unknown types.

mod support;

use cubrid_schema::catalog::{capture, CaptureOptions, CatalogQuery, CatalogValue};
use cubrid_schema::snapshot::{Snapshot, SnapshotError, FORMAT, FORMAT_VERSION};
use support::RecordedSource;

const SERVER: &str = "cubrid-11.4.7";

fn snapshot(source: &mut RecordedSource, at: &str) -> Snapshot {
    Snapshot::from_capture(capture(source, &CaptureOptions::default()).unwrap(), at)
}

#[test]
fn envelope_declares_format_scope_completeness_and_exclusions() {
    let snap = snapshot(
        &mut RecordedSource::new(SERVER, "bob"),
        "2026-12-22T00:00:00Z",
    );
    let json: serde_json::Value = serde_json::from_str(&snap.to_json()).unwrap();
    assert_eq!(json["format"], FORMAT);
    assert_eq!(json["format_version"], FORMAT_VERSION);
    assert_eq!(json["capture"]["reader"]["user"], "BOB");
    assert_eq!(json["capture"]["server_version"], "11.4.7.1995");
    assert_eq!(json["scope"]["kind"], "all_visible");
    assert_eq!(json["completeness"]["complete"], false);
    assert_eq!(
        json["completeness"]["other_owners"]["visibility"],
        "partial"
    );
    assert_eq!(json["completeness"]["capture_consistency"], "unknown");
    assert_eq!(
        json["excluded_from_comparison"],
        serde_json::json!(["capture", "serials[].operational"])
    );
    assert_eq!(json["tables"][0]["name"]["owner"], "ALICE");
}

#[test]
fn round_trip_is_lossless() {
    let snap = snapshot(
        &mut RecordedSource::new(SERVER, "dba"),
        "2026-12-22T00:00:00Z",
    );
    let text = snap.to_json();
    let back = Snapshot::from_json(&text).unwrap();
    assert_eq!(back, snap);
    assert_eq!(back.to_json(), text);
}

#[test]
fn repeated_captures_of_unchanged_structure_are_equivalent() {
    let first = snapshot(
        &mut RecordedSource::new(SERVER, "dba"),
        "2026-12-22T00:00:00Z",
    );

    // A later capture: different time, serials used since, rows returned in
    // a different order.
    let mut serials = RecordedSource::new(SERVER, "dba").rows(&CatalogQuery::Serials);
    let current = serials
        .columns
        .iter()
        .position(|c| c == "current_val")
        .unwrap();
    for row in &mut serials.rows {
        row[current] = CatalogValue::Text("4242".into());
    }
    serials.rows.reverse();
    let mut attributes = RecordedSource::new(SERVER, "dba").rows(&CatalogQuery::Attributes);
    attributes.rows.reverse();
    let mut classes = RecordedSource::new(SERVER, "dba").rows(&CatalogQuery::Classes);
    classes.rows.reverse();
    let mut source = RecordedSource::new(SERVER, "dba")
        .with_rows(CatalogQuery::Serials, serials)
        .with_rows(CatalogQuery::Attributes, attributes)
        .with_rows(CatalogQuery::Classes, classes);
    let second = snapshot(&mut source, "2026-12-23T09:30:00Z");

    assert_ne!(first, second);
    assert!(first.equivalent(&second));
    assert_eq!(
        first.comparable().to_json(),
        second.comparable().to_json(),
        "byte-identical once declared metadata is excluded"
    );
}

#[test]
fn structural_change_is_not_equivalent() {
    let first = snapshot(
        &mut RecordedSource::new(SERVER, "dba"),
        "2026-12-22T00:00:00Z",
    );
    let mut second = first.clone();
    second.tables[0].columns.pop();
    assert!(!first.equivalent(&second));
}

#[test]
fn incompatible_format_versions_and_other_files_are_rejected() {
    let snap = snapshot(
        &mut RecordedSource::new(SERVER, "alice"),
        "2026-12-22T00:00:00Z",
    );
    let mut json: serde_json::Value = serde_json::from_str(&snap.to_json()).unwrap();

    json["format_version"] = serde_json::json!(FORMAT_VERSION + 1);
    match Snapshot::from_json(&json.to_string()) {
        Err(SnapshotError::IncompatibleVersion { found }) => {
            assert_eq!(found, u64::from(FORMAT_VERSION + 1))
        }
        other => panic!("expected IncompatibleVersion, got {other:?}"),
    }

    json["format"] = serde_json::json!("something-else");
    assert!(matches!(
        Snapshot::from_json(&json.to_string()),
        Err(SnapshotError::WrongFormat { .. })
    ));
    assert!(matches!(
        Snapshot::from_json("not json"),
        Err(SnapshotError::Invalid(_))
    ));
}

#[test]
fn unknown_types_are_preserved() {
    let mut attributes = RecordedSource::new(SERVER, "alice").rows(&CatalogQuery::Attributes);
    let data_type = attributes
        .columns
        .iter()
        .position(|c| c == "data_type")
        .unwrap();
    attributes.rows[0][data_type] = CatalogValue::Text("FUTURE_VECTOR".into());
    let mut source =
        RecordedSource::new(SERVER, "alice").with_rows(CatalogQuery::Attributes, attributes);
    let snap = snapshot(&mut source, "2026-12-22T00:00:00Z");
    let text = snap.to_json();
    assert!(text.contains("\"FUTURE_VECTOR\""));
    let back = Snapshot::from_json(&text).unwrap();
    assert!(back
        .tables
        .iter()
        .flat_map(|t| &t.columns)
        .any(|c| c.data_type.name == "FUTURE_VECTOR"));
}

#[test]
fn duplicate_qualified_names_are_rejected_but_other_owners_are_not() {
    let snap = snapshot(
        &mut RecordedSource::new(SERVER, "dba"),
        "2026-12-22T00:00:00Z",
    );
    // Each family: duplicating an entry in the saved JSON must be rejected
    // with the family and qualified name, instead of one copy silently
    // replacing the other during a diff.
    for family in ["tables", "views", "serials"] {
        let mut json: serde_json::Value = serde_json::from_str(&snap.to_json()).unwrap();
        let first = json[family][0].clone();
        assert!(!first.is_null(), "fixture has no {family}");
        json[family].as_array_mut().unwrap().push(first);
        match Snapshot::from_json(&json.to_string()) {
            Err(SnapshotError::DuplicateObject {
                family: found,
                name,
            }) => {
                assert_eq!(found, &family[..family.len() - 1]);
                assert!(name.contains('.'), "{name}");
            }
            other => panic!("expected DuplicateObject for {family}, got {other:?}"),
        }
    }

    // The same object name under a different owner is a different object.
    let mut json: serde_json::Value = serde_json::from_str(&snap.to_json()).unwrap();
    let mut other_owner = json["tables"][0].clone();
    other_owner["name"]["owner"] = serde_json::json!("SOMEONE_ELSE");
    json["tables"].as_array_mut().unwrap().push(other_owner);
    let back = Snapshot::from_json(&json.to_string()).unwrap();
    assert_eq!(back.tables.len(), snap.tables.len() + 1);
}
