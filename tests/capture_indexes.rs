//! Constraint and index capture against rows recorded from CUBRID 11.4.7.

mod support;

use cubrid_schema::catalog::{capture, CaptureOptions, CatalogQuery};
use cubrid_schema::model::{Direction, Index, IndexKind, QualifiedName, Table};
use support::RecordedSource;

const SERVER: &str = "cubrid-11.4.7";

fn child(role: &str) -> Table {
    let mut source = RecordedSource::new(SERVER, role);
    let capture = capture(&mut source, &CaptureOptions::owners(["alice"])).unwrap();
    capture
        .tables
        .into_iter()
        .find(|t| t.name == QualifiedName::new("ALICE", "child"))
        .expect("child captured")
}

fn index<'a>(table: &'a Table, name: &str) -> &'a Index {
    table
        .indexes
        .iter()
        .find(|i| i.name == name)
        .unwrap_or_else(|| panic!("{name} not captured"))
}

fn key_columns(index: &Index) -> Vec<Option<&str>> {
    index.keys.iter().map(|k| k.column.as_deref()).collect()
}

#[test]
fn composite_foreign_key_keeps_column_pairing_and_order() {
    let child = child("alice");
    let fk = index(&child, "fk_child_parent");
    assert_eq!(fk.kind, IndexKind::ForeignKey);
    assert_eq!(key_columns(fk), [Some("x"), Some("y")]);
    let target = fk
        .references
        .as_ref()
        .expect("target from SHOW CREATE TABLE");
    assert_eq!(target.table, QualifiedName::new("ALICE", "parent"));
    assert_eq!(fk.column_pairs(), [(Some("x"), "a"), (Some("y"), "b")]);
    assert_eq!(target.on_delete.as_deref(), Some("CASCADE"));
    assert_eq!(target.on_update.as_deref(), Some("RESTRICT"));
    assert!(
        !child
            .coverage
            .iter()
            .any(|n| n.path.starts_with("indexes/fk_child_parent")),
        "the owner sees the referenced table"
    );
}

#[test]
fn primary_unique_and_ordered_keys_are_captured() {
    let child = child("alice");
    let names: Vec<&str> = child.indexes.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "fk_child_parent",
            "idx_child_filtered",
            "idx_child_lower",
            "idx_child_prefix",
            "idx_child_qty_desc",
            "pk_child_id",
            "uq_child_xy"
        ]
    );
    assert_eq!(index(&child, "pk_child_id").kind, IndexKind::PrimaryKey);

    let unique = index(&child, "uq_child_xy");
    assert_eq!(unique.kind, IndexKind::Unique);
    assert_eq!(
        key_columns(unique),
        [Some("y"), Some("x")],
        "not alphabetical"
    );

    let desc = index(&child, "idx_child_qty_desc");
    let directions: Vec<Direction> = desc.keys.iter().map(|k| k.direction).collect();
    assert_eq!(directions, [Direction::Desc, Direction::Asc]);
    assert_eq!(key_columns(desc), [Some("qty"), Some("id")]);

    assert_eq!(
        index(&child, "idx_child_prefix").keys[0].prefix_length,
        Some(5)
    );
    assert_eq!(
        index(&child, "idx_child_qty_desc").keys[0].prefix_length,
        None
    );
    assert_eq!(
        index(&child, "idx_child_filtered").filter.as_deref(),
        Some("[alice.child].qty>10")
    );

    let mut source = RecordedSource::new(SERVER, "alice");
    let parent = capture(&mut source, &CaptureOptions::owners(["alice"]))
        .unwrap()
        .tables
        .into_iter()
        .find(|t| t.name.name == "parent")
        .unwrap();
    let pk = index(&parent, "pk_parent");
    assert_eq!(pk.kind, IndexKind::PrimaryKey);
    assert_eq!(key_columns(pk), [Some("a"), Some("b")]);
}

#[test]
fn function_index_keeps_text_and_carries_a_coverage_reason() {
    let child = child("alice");
    let lower = index(&child, "idx_child_lower");
    assert_eq!(lower.keys[0].column, None);
    assert_eq!(
        lower.keys[0].expression.as_deref(),
        Some("lower([alice.child].[y])")
    );
    assert!(child
        .coverage
        .iter()
        .any(|n| n.path == "indexes/idx_child_lower/keys/0"
            && n.reason == "unsupported_index_expression"));
}

#[test]
fn hidden_referenced_table_carries_a_coverage_reason() {
    // bob may read alice.child but not alice.parent.
    let child = child("bob");
    let fk = index(&child, "fk_child_parent");
    assert_eq!(
        fk.references.as_ref().map(|t| t.table.clone()),
        Some(QualifiedName::new("ALICE", "parent")),
        "SHOW CREATE TABLE still names the target"
    );
    assert!(child
        .coverage
        .iter()
        .any(|n| n.path == "indexes/fk_child_parent/references"
            && n.reason == "referenced_object_not_visible"));
}

#[test]
fn unavailable_show_create_table_leaves_the_target_unknown() {
    let mut source = RecordedSource::new(SERVER, "alice").with_rows(
        CatalogQuery::ShowCreateTable(QualifiedName::new("ALICE", "child")),
        cubrid_schema::catalog::Rows::new(&["TABLE", "CREATE TABLE"], vec![]),
    );
    let capture = capture(&mut source, &CaptureOptions::owners(["alice"])).unwrap();
    let child = capture
        .tables
        .iter()
        .find(|t| t.name.name == "child")
        .unwrap();
    assert_eq!(index(child, "fk_child_parent").references, None);
    assert!(child
        .coverage
        .iter()
        .any(|n| n.path == "indexes/fk_child_parent/references"
            && n.reason == "show_create_table_unavailable"));
    assert!(!capture.is_complete());
}

#[test]
fn fewer_key_rows_than_key_count_is_reported() {
    let rows = RecordedSource::new(SERVER, "alice").rows(&CatalogQuery::IndexKeys);
    let mut trimmed = rows.clone();
    let name = trimmed
        .columns
        .iter()
        .position(|c| c == "index_name")
        .unwrap();
    let order = trimmed
        .columns
        .iter()
        .position(|c| c == "key_order")
        .unwrap();
    trimmed.rows.retain(|r| {
        !(r[name] == cubrid_schema::catalog::CatalogValue::Text("uq_child_xy".into())
            && r[order] == cubrid_schema::catalog::CatalogValue::Int(1))
    });
    let mut source =
        RecordedSource::new(SERVER, "alice").with_rows(CatalogQuery::IndexKeys, trimmed);
    let capture = capture(&mut source, &CaptureOptions::owners(["alice"])).unwrap();
    let child = capture
        .tables
        .iter()
        .find(|t| t.name.name == "child")
        .unwrap();
    assert!(child
        .coverage
        .iter()
        .any(|n| n.path == "indexes/uq_child_xy/keys" && n.reason == "index_keys_incomplete"));
}
