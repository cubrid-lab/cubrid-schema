//! View and serial capture against rows recorded from CUBRID 11.4.7.

mod support;

use cubrid_schema::catalog::{
    capture, CaptureOptions, CatalogQuery, CatalogSource, CatalogValue, Rows, SourceError,
};
use cubrid_schema::model::{AutoIncrementTarget, QualifiedName, Serial};
use support::RecordedSource;

const SERVER: &str = "cubrid-11.4.7";

fn serial<'a>(serials: &'a [Serial], owner: &str, name: &str) -> &'a Serial {
    serials
        .iter()
        .find(|s| s.name == QualifiedName::new(owner, name))
        .unwrap_or_else(|| panic!("{owner}.{name} not captured"))
}

#[test]
fn granted_view_keeps_text_and_column_order() {
    let mut source = RecordedSource::new(SERVER, "bob");
    let capture = capture(&mut source, &CaptureOptions::default()).unwrap();
    assert_eq!(capture.views.len(), 1);
    let view = &capture.views[0];
    assert_eq!(view.name, QualifiedName::new("ALICE", "v_parent"));
    let columns: Vec<&str> = view.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(columns, ["a", "b", "label"]);
    assert_eq!(
        view.definition.as_deref(),
        Some(
            "select [alice.parent].[a], [alice.parent].[b], [alice.parent].[label] \
             from [alice.parent] [alice.parent] where [alice.parent].[a]>0"
        )
    );
    assert!(view.coverage.is_empty());
    assert!(
        capture.tables.iter().all(|t| t.name.name != "v_parent"),
        "a view is not a table"
    );
}

#[test]
fn view_without_definition_privilege_remains_partial() {
    let empty = Rows {
        columns: RecordedSource::new(SERVER, "bob")
            .rows(&CatalogQuery::Views)
            .columns,
        rows: Vec::new(),
    };
    let mut source = RecordedSource::new(SERVER, "bob").with_rows(CatalogQuery::Views, empty);
    let capture = capture(&mut source, &CaptureOptions::default()).unwrap();
    let view = &capture.views[0];
    assert_eq!(view.definition, None);
    assert_eq!(view.columns.len(), 3, "columns stay visible");
    assert_eq!(view.coverage.len(), 1);
    assert_eq!(view.coverage[0].path, "definition");
    assert_eq!(view.coverage[0].reason, "view_definition_not_visible");
    assert!(!capture.is_complete());
}

#[test]
fn serials_keep_structure_and_separate_operational_state() {
    let mut source = RecordedSource::new(SERVER, "dba");
    let capture = capture(&mut source, &CaptureOptions::default()).unwrap();
    let names: Vec<String> = capture.serials.iter().map(|s| s.name.to_string()).collect();
    assert_eq!(
        names,
        ["ALICE.child_ai_id", "ALICE.s_alice", "CAROL.s_carol"]
    );

    let s = serial(&capture.serials, "ALICE", "s_alice");
    assert_eq!(s.increment.as_deref(), Some("5"));
    assert_eq!(s.min_value.as_deref(), Some("100"));
    assert_eq!(s.max_value.as_deref(), Some("10000"));
    assert_eq!(s.cycle, Some(false));
    assert_eq!(s.cache, Some(10));
    assert_eq!(s.auto_increment, None);
    assert_eq!(s.start_value, None, "11.4.7 does not expose start_val");
    assert_eq!(s.operational.current_value.as_deref(), Some("100"));
    assert_eq!(s.operational.started, Some(false));
    assert!(s.coverage.is_empty());

    let ai = serial(&capture.serials, "ALICE", "child_ai_id");
    assert_eq!(
        ai.auto_increment,
        Some(AutoIncrementTarget {
            table: QualifiedName::new("ALICE", "child"),
            column: "id".into()
        })
    );

    let carol = serial(&capture.serials, "CAROL", "s_carol");
    assert_eq!(
        carol.max_value.as_deref(),
        Some("99999999999999999999999999999999999999"),
        "NUMERIC(38,0) survives as text"
    );
    assert_eq!(capture.unobservable, ["serial.start_value"]);
}

#[test]
fn sequence_use_alone_is_not_a_structural_change() {
    let before = capture(
        &mut RecordedSource::new(SERVER, "alice"),
        &CaptureOptions::owners(["alice"]),
    )
    .unwrap();

    // The same catalog after s_alice and the AUTO_INCREMENT serial were used.
    let mut rows = RecordedSource::new(SERVER, "alice").rows(&CatalogQuery::Serials);
    let current = rows
        .columns
        .iter()
        .position(|c| c == "current_val")
        .unwrap();
    let started = rows.columns.iter().position(|c| c == "started").unwrap();
    for row in &mut rows.rows {
        row[current] = CatalogValue::Text("1105".into());
        row[started] = CatalogValue::Int(1);
    }
    let after = capture(
        &mut RecordedSource::new(SERVER, "alice").with_rows(CatalogQuery::Serials, rows),
        &CaptureOptions::owners(["alice"]),
    )
    .unwrap();

    assert_ne!(before, after, "operational state did change");
    assert_eq!(before.structure(), after.structure());
}

/// Wraps a source and records every SQL statement capture sends.
struct Spy {
    inner: RecordedSource,
    sql: Vec<String>,
}

impl CatalogSource for Spy {
    fn fetch(&mut self, query: &CatalogQuery) -> Result<Rows, SourceError> {
        self.sql.push(query.sql());
        self.inner.fetch(query)
    }
}

#[test]
fn capture_only_reads_and_never_touches_serial_values() {
    let mut spy = Spy {
        inner: RecordedSource::new(SERVER, "dba"),
        sql: Vec::new(),
    };
    capture(&mut spy, &CaptureOptions::default()).unwrap();
    assert!(!spy.sql.is_empty());
    for sql in &spy.sql {
        let upper = sql.to_ascii_uppercase();
        assert!(
            upper.starts_with("SELECT ") || upper.starts_with("SHOW CREATE TABLE "),
            "{sql}"
        );
        assert!(
            !upper.contains("NEXT_VALUE") && !upper.contains("CURRENT_VALUE"),
            "{sql}"
        );
    }
}
