//! Offline snapshot comparison, built from rows recorded on CUBRID 11.4.7.

mod support;

use cubrid_schema::catalog::{capture, CaptureOptions};
use cubrid_schema::diff::{diff, Change, ChangeKind, Outcome};
use cubrid_schema::model::{Column, ColumnDefault, DataType};
use cubrid_schema::snapshot::Snapshot;
use support::RecordedSource;

const SERVER: &str = "cubrid-11.4.7";

fn snapshot(role: &str, options: CaptureOptions) -> Snapshot {
    let capture = capture(&mut RecordedSource::new(SERVER, role), &options).unwrap();
    Snapshot::from_capture(capture, "2026-12-22T00:00:00Z")
}

fn summary(changes: &[Change]) -> Vec<(ChangeKind, &str)> {
    changes.iter().map(|c| (c.kind, c.path.as_str())).collect()
}

fn new_column(name: &str, ordinal: i64) -> Column {
    Column {
        name: name.into(),
        ordinal,
        data_type: DataType {
            name: "INTEGER".into(),
            precision: Some(10),
            scale: Some(0),
            charset: None,
            collation: None,
            domain: None,
        },
        nullable: Some(true),
        default: ColumnDefault::None,
        inherited_from: None,
    }
}

#[test]
fn equal_inputs_yield_no_differences() {
    let a = snapshot("dba", CaptureOptions::default());
    let mut b = snapshot("dba", CaptureOptions::default());
    b.capture.captured_at = "2027-01-01T00:00:00Z".into();
    let report = diff(&a, &b);
    assert_eq!(report.outcome, Outcome::Equivalent);
    assert!(report.changes.is_empty());
}

#[test]
fn adding_a_column_yields_one_change_wherever_it_lands() {
    let before = snapshot("alice", CaptureOptions::owners(["alice"]));
    for position in [6, 1] {
        let mut after = before.clone();
        let parent = after
            .tables
            .iter_mut()
            .find(|t| t.name.name == "parent")
            .unwrap();
        for column in &mut parent.columns {
            if column.ordinal >= position {
                column.ordinal += 1;
            }
        }
        parent.columns.push(new_column("extra", position));
        after.normalize();
        let report = diff(&before, &after);
        assert_eq!(
            summary(&report.changes),
            [(ChangeKind::Added, "tables/ALICE.parent/columns/extra")],
            "inserted at {position}"
        );
        assert_eq!(report.outcome, Outcome::Drift);
    }
}

#[test]
fn lost_catalog_visibility_yields_indeterminate_not_removed() {
    // Same database: first read by the owner, then by bob, who lost sight of
    // everything but the granted table and view.
    let before = snapshot("alice", CaptureOptions::owners(["alice"]));
    let after = snapshot("bob", CaptureOptions::owners(["alice"]));
    let report = diff(&before, &after);
    assert_eq!(
        summary(&report.changes),
        [
            (ChangeKind::Indeterminate, "tables/ALICE.order item"),
            (ChangeKind::Indeterminate, "tables/ALICE.parent"),
        ]
    );
    assert!(report
        .changes
        .iter()
        .all(|c| c.reason.as_deref() == Some("privilege_filtered")));
    assert_eq!(report.outcome, Outcome::Indeterminate);
}

#[test]
fn a_drop_seen_with_complete_coverage_is_removed() {
    let before = snapshot("alice", CaptureOptions::owners(["alice"]));
    let mut after = before.clone();
    after.tables.retain(|t| t.name.name != "order item");
    let report = diff(&before, &after);
    assert_eq!(
        summary(&report.changes),
        [(ChangeKind::Removed, "tables/ALICE.order item")]
    );
}

#[test]
fn field_changes_are_changed_unless_a_side_could_not_read_them() {
    let before = snapshot("alice", CaptureOptions::owners(["alice"]));
    let mut after = before.clone();
    let parent = after
        .tables
        .iter_mut()
        .find(|t| t.name.name == "parent")
        .unwrap();
    let label = parent
        .columns
        .iter_mut()
        .find(|c| c.name == "label")
        .unwrap();
    label.default = ColumnDefault::CatalogText { text: "n/a".into() };
    let note = parent
        .columns
        .iter_mut()
        .find(|c| c.name == "note")
        .unwrap();
    note.default = ColumnDefault::Unknown {
        reason: "catalog_field_missing".into(),
    };
    parent
        .coverage
        .push(cubrid_schema::model::CoverageNote::new(
            "columns/note/default_value",
            "catalog_field_missing",
        ));
    let report = diff(&before, &after);
    assert_eq!(
        summary(&report.changes),
        [
            (
                ChangeKind::Changed,
                "tables/ALICE.parent/columns/label/default"
            ),
            (
                ChangeKind::Indeterminate,
                "tables/ALICE.parent/columns/note/default"
            ),
        ]
    );
    assert_eq!(
        report.changes[1].reason.as_deref(),
        Some("catalog_field_missing")
    );
}

#[test]
fn owner_outside_the_later_scope_is_indeterminate() {
    let before = snapshot("dba", CaptureOptions::owners(["alice", "carol"]));
    let after = snapshot("dba", CaptureOptions::owners(["alice"]));
    let report = diff(&before, &after);
    assert!(!report.changes.is_empty());
    assert!(report
        .changes
        .iter()
        .all(|c| c.kind == ChangeKind::Indeterminate
            && c.path.contains("CAROL.")
            && c.reason.as_deref() == Some("owner_outside_scope")));
}

#[test]
fn serial_use_is_not_drift_but_a_new_increment_is() {
    let before = snapshot("alice", CaptureOptions::owners(["alice"]));
    let mut after = before.clone();
    for serial in &mut after.serials {
        serial.operational.current_value = Some("999".into());
        serial.operational.started = Some(true);
    }
    assert_eq!(diff(&before, &after).outcome, Outcome::Equivalent);
    let s = after
        .serials
        .iter_mut()
        .find(|s| s.name.name == "s_alice")
        .unwrap();
    s.increment = Some("10".into());
    assert_eq!(
        summary(&diff(&before, &after).changes),
        [(ChangeKind::Changed, "serials/ALICE.s_alice/increment")]
    );
}

#[test]
fn a_changed_table_option_is_drift() {
    let before = snapshot("alice", CaptureOptions::owners(["alice"]));
    let mut after = before.clone();
    after.tables[0].reuse_oid = Some(false);
    let report = diff(&before, &after);
    assert_eq!(
        summary(&report.changes),
        [(ChangeKind::Changed, "tables/ALICE.child/reuse_oid")]
    );
}

#[test]
fn a_table_option_missing_from_an_older_snapshot_is_indeterminate() {
    let after = snapshot("alice", CaptureOptions::owners(["alice"]));
    assert!(after.tables[0].reuse_oid.is_some());
    let mut before = after.clone();
    // Snapshots written before the option was recorded leave it out.
    before.tables[0].reuse_oid = None;
    let report = diff(&before, &after);
    assert_eq!(
        summary(&report.changes),
        [(ChangeKind::Indeterminate, "tables/ALICE.child/reuse_oid")]
    );
    assert_eq!(
        report.changes[0].reason.as_deref(),
        Some("reuse_oid_unknown")
    );
}

#[test]
fn column_metadata_coverage_notes_map_to_model_fields() {
    use cubrid_schema::model::{CoverageNote, QualifiedName};

    let base = snapshot("alice", CaptureOptions::owners(["alice"]));
    let mut cleared = base.clone();
    let child = cleared
        .tables
        .iter_mut()
        .find(|t| t.name.name == "child")
        .unwrap();
    child
        .columns
        .iter_mut()
        .find(|c| c.name == "y")
        .unwrap()
        .data_type
        .charset = None;
    child
        .coverage
        .push(CoverageNote::new("columns/y/charset", "catalog_field_missing"));

    for (before, after) in [(&base, &cleared), (&cleared, &base)] {
        let report = diff(before, after);
        assert_eq!(
            summary(&report.changes),
            [(
                ChangeKind::Indeterminate,
                "tables/ALICE.child/columns/y/data_type",
            )]
        );
        assert_eq!(
            report.changes[0].reason.as_deref(),
            Some("catalog_field_missing")
        );
    }

    let cases: [(&str, &str); 5] = [
        ("collation", "tables/ALICE.child/columns/y/data_type"),
        (
            "domain_class_name",
            "tables/ALICE.child/columns/y/data_type",
        ),
        (
            "domain_owner_name",
            "tables/ALICE.child/columns/y/data_type",
        ),
        (
            "from_class_name",
            "tables/ALICE.child/columns/y/inherited_from",
        ),
        (
            "from_owner_name",
            "tables/ALICE.child/columns/y/inherited_from",
        ),
    ];
    for (note_field, expected_path) in cases {
        let mut modified = base.clone();
        let child = modified
            .tables
            .iter_mut()
            .find(|t| t.name.name == "child")
            .unwrap();
        let col = child.columns.iter_mut().find(|c| c.name == "y").unwrap();
        match note_field {
            "collation" => col.data_type.collation = None,
            "domain_class_name" | "domain_owner_name" => {
                col.data_type.domain = Some(QualifiedName::new("ALICE", "parent"));
            }
            "from_class_name" | "from_owner_name" => {
                col.inherited_from = Some(QualifiedName::new("ALICE", "parent"));
            }
            other => unreachable!("unexpected note field: {other}"),
        }
        child.coverage.push(CoverageNote::new(
            format!("columns/y/{note_field}"),
            "catalog_field_missing",
        ));
        let report = diff(&base, &modified);
        assert_eq!(
            summary(&report.changes),
            [(ChangeKind::Indeterminate, expected_path)],
            "note field {note_field}"
        );
        assert_eq!(
            report.changes[0].reason.as_deref(),
            Some("catalog_field_missing"),
            "note field {note_field}"
        );
    }

    let mut other_note = base.clone();
    let child = other_note
        .tables
        .iter_mut()
        .find(|t| t.name.name == "child")
        .unwrap();
    child
        .columns
        .iter_mut()
        .find(|c| c.name == "y")
        .unwrap()
        .data_type
        .charset = None;
    child
        .coverage
        .push(CoverageNote::new("columns/x/charset", "catalog_field_missing"));
    let report = diff(&base, &other_note);
    assert_eq!(
        summary(&report.changes),
        [(
            ChangeKind::Changed,
            "tables/ALICE.child/columns/y/data_type"
        )]
    );
    assert_eq!(report.changes[0].reason, None);
}
