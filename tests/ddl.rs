//! DDL export from snapshots built on rows recorded from CUBRID 11.4.7.
//! The live round trip (export, re-create, capture, compare) is in
//! tests/live.rs.

mod support;

use cubrid_schema::catalog::{capture, CaptureOptions};
use cubrid_schema::ddl::{export, Warning};
use cubrid_schema::model::{ColumnDefault, CoverageNote, QualifiedName, View};
use cubrid_schema::snapshot::Snapshot;
use support::RecordedSource;

const SERVER: &str = "cubrid-11.4.7";

fn snapshot(role: &str, options: CaptureOptions) -> Snapshot {
    let capture = capture(&mut RecordedSource::new(SERVER, role), &options).unwrap();
    Snapshot::from_capture(capture, "2026-12-22T00:00:00Z")
}

fn reasons(warnings: &[Warning]) -> Vec<(String, String, String)> {
    warnings
        .iter()
        .map(|w| (w.object.clone(), w.part.clone(), w.reason.clone()))
        .collect()
}

fn position(statements: &[String], prefix: &str) -> usize {
    statements
        .iter()
        .position(|s| s.starts_with(prefix))
        .unwrap_or_else(|| panic!("no statement starting with {prefix}"))
}

#[test]
fn statements_follow_dependency_order_and_keep_quoting() {
    let ddl = export(&snapshot("dba", CaptureOptions::default()));
    let s = &ddl.statements;
    let serial = position(s, "CREATE SERIAL [alice].[s_alice]");
    let parent = position(s, "CREATE TABLE [alice].[parent]");
    let child = position(s, "CREATE TABLE [alice].[child]");
    let fk = position(
        s,
        "ALTER TABLE [alice].[child] ADD CONSTRAINT [fk_child_parent]",
    );
    let view = position(s, "CREATE VIEW [alice].[v_parent]");
    let last_table = s
        .iter()
        .rposition(|x| x.starts_with("CREATE TABLE"))
        .unwrap();
    assert!(
        serial < child && serial < parent,
        "standalone serials first"
    );
    assert!(fk > last_table, "foreign keys after every table");
    assert!(view > fk, "views last");
    assert_eq!(
        s[fk],
        "ALTER TABLE [alice].[child] ADD CONSTRAINT [fk_child_parent] FOREIGN KEY ([x], [y]) \
         REFERENCES [alice].[parent] ([a], [b]) ON DELETE CASCADE ON UPDATE RESTRICT"
    );
    let quoted = &s[position(s, "CREATE TABLE [alice].[order item]")];
    assert!(quoted.contains("[select] INTEGER"), "{quoted}");
    assert!(quoted.contains("[mixed case] CHAR(3) COLLATE iso88591_bin DEFAULT 'abc'"));
    let parent_sql = &s[parent];
    assert!(parent_sql.contains("[created] DATETIME DEFAULT SYS_DATETIME"));
    assert!(parent_sql.contains("[label] VARCHAR(100) COLLATE iso88591_bin DEFAULT 'none'"));
    assert!(parent_sql.contains("CONSTRAINT [pk_parent] PRIMARY KEY ([a], [b])"));
    assert!(s
        .iter()
        .any(|x| x == "CREATE INDEX [idx_child_qty_desc] ON [alice].[child] ([qty] DESC, [id])"));
    assert!(s
        .iter()
        .any(|x| x == "CREATE INDEX [idx_child_prefix] ON [alice].[child] ([descr](5))"));
    assert!(
        !s.iter().any(|x| x.contains("child_ai_id")),
        "AUTO_INCREMENT serials come from the column"
    );
    assert!(s[child].contains("[id] INTEGER AUTO_INCREMENT(1, 1) NOT NULL"));
}

#[test]
fn unsupported_parts_are_left_out_with_machine_readable_warnings() {
    let ddl = export(&snapshot("dba", CaptureOptions::owners(["alice"])));
    assert!(!ddl.complete);
    assert_eq!(
        reasons(&ddl.warnings),
        [
            (
                "serials/ALICE.s_alice".into(),
                "start_value".into(),
                "serial_start_value_unobservable".into()
            ),
            (
                "tables/ALICE.child".into(),
                "columns/id".into(),
                "auto_increment_seed_from_min_value".into()
            ),
            (
                "tables/ALICE.child".into(),
                "indexes/idx_child_lower".into(),
                "unsupported_index_expression".into()
            ),
        ]
    );
    assert!(!ddl.statements.iter().any(|s| s.contains("idx_child_lower")));

    let sql = ddl.to_sql();
    let parsed: Vec<Warning> = sql
        .lines()
        .filter_map(|l| l.strip_prefix("-- cubrid-schema:warning "))
        .map(|j| serde_json::from_str(j).expect("warning comment is JSON"))
        .collect();
    assert_eq!(parsed, ddl.warnings);
}

fn alice_serial(snap: &mut Snapshot) -> &mut cubrid_schema::model::Serial {
    snap.serials
        .iter_mut()
        .find(|s| s.name.name == "s_alice")
        .unwrap()
}

#[test]
fn malformed_required_serial_parameters_omit_the_statement() {
    let base = snapshot("alice", CaptureOptions::owners(["alice"]));
    for (field, value) in [
        ("increment", "1-2"),
        ("increment", "-"),
        ("increment", ""),
        ("min_value", "--1"),
        ("max_value", "10-"),
    ] {
        let mut snap = base.clone();
        let serial = alice_serial(&mut snap);
        let parameter = match field {
            "increment" => &mut serial.increment,
            "min_value" => &mut serial.min_value,
            "max_value" => &mut serial.max_value,
            _ => unreachable!(),
        };
        *parameter = Some(value.into());

        let ddl = export(&snap);
        assert!(!ddl.complete);
        assert!(
            !ddl.to_sql().contains("CREATE SERIAL [alice].[s_alice]"),
            "{field} = {value:?}"
        );
        assert!(reasons(&ddl.warnings).contains(&(
            "serials/ALICE.s_alice".into(),
            String::new(),
            "serial_parameter_unknown".into()
        )));
    }
}

#[test]
fn malformed_serial_start_warns_and_keeps_the_other_clauses() {
    let mut snap = snapshot("alice", CaptureOptions::owners(["alice"]));
    alice_serial(&mut snap).start_value = Some("1-2".into());
    let ddl = export(&snap);
    let prefix = "CREATE SERIAL [alice].[s_alice]";
    assert_eq!(
        ddl.statements[position(&ddl.statements, prefix)],
        format!("{prefix} INCREMENT BY 5 MINVALUE 100 MAXVALUE 10000 NOCYCLE CACHE 10")
    );
    assert!(reasons(&ddl.warnings).contains(&(
        "serials/ALICE.s_alice".into(),
        "start_value".into(),
        "serial_start_value_unobservable".into()
    )));
}

#[test]
fn signed_and_wide_serial_parameters_keep_their_digits() {
    let mut snap = snapshot("alice", CaptureOptions::owners(["alice"]));
    let serial = alice_serial(&mut snap);
    let maximum = "12345678901234567890123456789012345678";
    serial.start_value = Some("200".into());
    serial.increment = Some("-5".into());
    serial.max_value = Some(maximum.into());

    let ddl = export(&snap);
    let prefix = "CREATE SERIAL [alice].[s_alice]";
    assert_eq!(
        ddl.statements[position(&ddl.statements, prefix)],
        format!("{prefix} START WITH 200 INCREMENT BY -5 MINVALUE 100 MAXVALUE {maximum} NOCYCLE CACHE 10")
    );
}

#[test]
fn hidden_targets_skip_the_foreign_key_and_dependent_view() {
    // bob sees child and v_parent but not parent.
    let ddl = export(&snapshot("bob", CaptureOptions::owners(["alice"])));
    assert!(ddl
        .statements
        .iter()
        .any(|s| s.starts_with("CREATE TABLE [alice].[child]")));
    assert!(!ddl.statements.iter().any(|s| s.contains("FOREIGN KEY")));
    assert!(!ddl.statements.iter().any(|s| s.starts_with("CREATE VIEW")));
    let warnings = reasons(&ddl.warnings);
    assert!(warnings.contains(&(
        "tables/ALICE.child".into(),
        "indexes/fk_child_parent".into(),
        "referenced_object_not_exported".into()
    )));
    assert!(warnings.contains(&(
        "views/ALICE.v_parent".into(),
        "definition".into(),
        "referenced_object_not_exported".into()
    )));
}

#[test]
fn partial_or_ambiguous_tables_are_not_exported() {
    let mut snap = snapshot("dba", CaptureOptions::owners(["alice"]));
    let parent = snap
        .tables
        .iter_mut()
        .find(|t| t.name.name == "parent")
        .unwrap();
    parent.coverage.push(CoverageNote::new(
        "columns/note/default_value",
        "catalog_field_missing",
    ));
    let item = snap
        .tables
        .iter_mut()
        .find(|t| t.name.name == "order item")
        .unwrap();
    item.columns[1].default = ColumnDefault::CatalogText {
        text: "USER".into(),
    };
    let ddl = export(&snap);
    assert!(!ddl
        .statements
        .iter()
        .any(|s| s.contains("[alice].[parent] (")));
    assert!(!ddl.statements.iter().any(|s| s.contains("[order item]")));
    let warnings = reasons(&ddl.warnings);
    assert!(warnings.contains(&(
        "tables/ALICE.parent".into(),
        "columns/note/default_value".into(),
        "object_partial".into()
    )));
    assert!(warnings.contains(&(
        "tables/ALICE.order item".into(),
        "columns/mixed case/default".into(),
        "default_ambiguous".into()
    )));
    // child's foreign key now points at a table that was not exported.
    assert!(!ddl.statements.iter().any(|s| s.contains("FOREIGN KEY")));
}

#[test]
fn cyclic_views_are_reported_not_ordered() {
    let mut snap = snapshot("dba", CaptureOptions::owners(["alice"]));
    let view = |name: &str, other: &str| View {
        name: QualifiedName::new("ALICE", name),
        columns: snap.views[0].columns.clone(),
        definition: Some(format!(
            "select [alice.{other}].[a] from [alice.{other}] [alice.{other}]"
        )),
        coverage: Vec::new(),
    };
    let a = view("loop_a", "loop_b");
    let b = view("loop_b", "loop_a");
    snap.views.push(a);
    snap.views.push(b);
    let ddl = export(&snap);
    assert!(ddl
        .statements
        .iter()
        .any(|s| s.starts_with("CREATE VIEW [alice].[v_parent]")));
    let warnings = reasons(&ddl.warnings);
    for name in ["loop_a", "loop_b"] {
        assert!(warnings.contains(&(
            format!("views/ALICE.{name}"),
            "definition".into(),
            "dependency_cycle_or_skipped".into()
        )));
    }
}

#[test]
fn review_edge_cases_are_exported_or_reported() {
    use cubrid_schema::model::{Direction, IndexKind};
    let mut snap = snapshot("dba", CaptureOptions::owners(["alice"]));

    // A unique index with a descending member keeps its order.
    let child = snap
        .tables
        .iter_mut()
        .find(|t| t.name.name == "child")
        .unwrap();
    let uq = child
        .indexes
        .iter_mut()
        .find(|i| i.name == "uq_child_xy")
        .unwrap();
    assert_eq!(uq.kind, IndexKind::Unique);
    uq.keys[0].direction = Direction::Desc;
    // The parent key is left out, so the foreign key must be too.
    let parent = snap
        .tables
        .iter_mut()
        .find(|t| t.name.name == "parent")
        .unwrap();
    parent.coverage.push(CoverageNote::new(
        "indexes/pk_parent/keys",
        "index_keys_incomplete",
    ));
    // An unknown table option is reported.
    let item = snap
        .tables
        .iter_mut()
        .find(|t| t.name.name == "order item")
        .unwrap();
    item.reuse_oid = None;
    // A string literal that looks like a reference is not a dependency.
    snap.views[0].definition = Some(format!(
        "{} and [alice.parent].[label] <> '[ghost.table]'",
        snap.views[0].definition.as_deref().unwrap()
    ));
    // A known start value seeds AUTO_INCREMENT.
    let ai = snap
        .serials
        .iter_mut()
        .find(|s| s.name.name == "child_ai_id")
        .unwrap();
    ai.start_value = Some("10".into());

    let ddl = export(&snap);
    assert!(ddl
        .statements
        .iter()
        .any(|s| s == "CREATE UNIQUE INDEX [uq_child_xy] ON [alice].[child] ([y] DESC, [x])"));
    assert!(ddl
        .statements
        .iter()
        .any(|s| s.contains("[id] INTEGER AUTO_INCREMENT(10, 1)")));
    assert!(!ddl.statements.iter().any(|s| s.contains("FOREIGN KEY")));
    assert!(ddl
        .statements
        .iter()
        .any(|s| s.starts_with("CREATE VIEW [alice].[v_parent]")));
    let warnings = reasons(&ddl.warnings);
    for expected in [
        (
            "tables/ALICE.child",
            "indexes/fk_child_parent",
            "referenced_key_not_exported",
        ),
        ("tables/ALICE.order item", "reuse_oid", "reuse_oid_unknown"),
        (
            "tables/ALICE.parent",
            "indexes/pk_parent",
            "index_keys_incomplete",
        ),
    ] {
        let expected = (
            expected.0.to_string(),
            expected.1.to_string(),
            expected.2.to_string(),
        );
        assert!(warnings.contains(&expected), "{expected:?} in {warnings:?}");
    }
    assert!(!warnings
        .iter()
        .any(|w| w.2 == "auto_increment_seed_from_min_value"));
}

#[test]
fn hidden_owners_make_the_export_partial() {
    let ddl = export(&snapshot("bob", CaptureOptions::default()));
    assert!(reasons(&ddl.warnings).contains(&(
        "snapshot".into(),
        "completeness".into(),
        "snapshot_coverage_incomplete".into()
    )));
    assert!(!ddl.complete);
}

#[test]
fn comments_in_view_definitions_are_skipped() {
    let base = snapshot("alice", CaptureOptions::default());
    let original = base.views[0].definition.clone().unwrap();
    let path = format!(
        "views/{}.{}",
        base.views[0].name.owner, base.views[0].name.name
    );
    let missing_reference = |definition: String| {
        let mut snap = base.clone();
        snap.views[0].definition = Some(definition);
        reasons(&export(&snap).warnings).contains(&(
            path.clone(),
            "definition".to_string(),
            "referenced_object_not_exported".to_string(),
        ))
    };
    // An apostrophe inside a comment does not hide the reference after it.
    assert!(missing_reference(format!(
        "{original} /* owner's note */ and exists (select 1 from [ghost.table])"
    )));
    assert!(missing_reference(format!(
        "{original} -- owner's note\n and exists (select 1 from [ghost.table])"
    )));
    // An apostrophe inside a bracketed identifier is not a string literal.
    assert!(missing_reference(format!(
        "{original} and exists (select [owner's id] from [ghost.table])"
    )));
    // A reference that only appears inside a comment is not a dependency.
    assert!(!missing_reference(format!(
        "{original} /* see [ghost.table] */"
    )));
    assert!(!missing_reference(format!(
        "{original} -- see [ghost.table]"
    )));
}
