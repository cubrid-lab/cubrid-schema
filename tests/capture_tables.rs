//! Table and column capture against rows recorded from CUBRID 11.4.7.

mod support;

use cubrid_schema::catalog::{capture, CaptureOptions, CatalogQuery};
use cubrid_schema::model::{ColumnDefault, Family, OwnerScope, QualifiedName, Table, Visibility};
use support::RecordedSource;

const SERVER: &str = "cubrid-11.4.7";

fn table<'a>(tables: &'a [Table], owner: &str, name: &str) -> &'a Table {
    tables
        .iter()
        .find(|t| t.name == QualifiedName::new(owner, name))
        .unwrap_or_else(|| panic!("{owner}.{name} not captured"))
}

#[test]
fn two_owners_and_a_quoted_identifier_keep_identity_and_order() {
    let mut source = RecordedSource::new(SERVER, "dba");
    let capture = capture(&mut source, &CaptureOptions::default()).unwrap();

    let names: Vec<String> = capture.tables.iter().map(|t| t.name.to_string()).collect();
    assert_eq!(
        names,
        [
            "ALICE.child",
            "ALICE.order item",
            "ALICE.parent",
            "CAROL.secret"
        ],
        "views are not tables and output is sorted by owner then name"
    );

    let quoted = table(&capture.tables, "ALICE", "order item");
    let columns: Vec<(&str, i64)> = quoted
        .columns
        .iter()
        .map(|c| (c.name.as_str(), c.ordinal))
        .collect();
    assert_eq!(columns, [("select", 0), ("mixed case", 1), ("id", 2)]);

    let child = table(&capture.tables, "ALICE", "child");
    let columns: Vec<&str> = child.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(
        columns,
        ["id", "y", "x", "qty", "descr"],
        "def_order, not name order"
    );

    assert_eq!(capture.reader.user, "DBA");
    assert!(capture.reader.is_dba);
    assert!(only_function_index_is_incomplete(&capture));
}

/// The fixture's function index is the one part a full-privilege capture
/// cannot complete (see tests/capture_indexes.rs).
fn only_function_index_is_incomplete(capture: &cubrid_schema::model::Capture) -> bool {
    let owners_complete = capture.owners.iter().all(|o| {
        o.families
            .values()
            .all(|f| f.visibility == Visibility::Complete)
    });
    let notes: Vec<(String, &str)> = capture
        .tables
        .iter()
        .flat_map(|t| {
            t.coverage
                .iter()
                .map(move |n| (format!("{}:{}", t.name, n.path), n.reason.as_str()))
        })
        .collect();
    owners_complete
        && notes
            == [(
                "ALICE.child:indexes/idx_child_lower/keys/0".to_string(),
                "unsupported_index_expression",
            )]
}

#[test]
fn types_nullability_and_defaults_are_preserved() {
    let mut source = RecordedSource::new(SERVER, "alice");
    let capture = capture(&mut source, &CaptureOptions::default()).unwrap();
    let parent = table(&capture.tables, "ALICE", "parent");
    let col = |name: &str| parent.columns.iter().find(|c| c.name == name).unwrap();

    let a = col("a");
    assert_eq!(a.data_type.name, "INTEGER");
    assert_eq!(a.nullable, Some(false));
    assert_eq!(a.default, ColumnDefault::None);
    assert_eq!(
        a.data_type.charset, None,
        "'Not applicable' is not a charset"
    );

    let b = col("b");
    assert_eq!(b.data_type.name, "STRING");
    assert_eq!(b.data_type.precision, Some(20));
    assert_eq!(b.data_type.collation.as_deref(), Some("iso88591_bin"));

    let amount = col("amount");
    assert_eq!(amount.data_type.name, "NUMERIC");
    assert_eq!(
        (amount.data_type.precision, amount.data_type.scale),
        (Some(12), Some(3))
    );
    assert_eq!(amount.nullable, Some(true));

    assert_eq!(
        col("label").default,
        ColumnDefault::CatalogText {
            text: "none".into()
        }
    );
    assert_eq!(
        col("created").default,
        ColumnDefault::CatalogText {
            text: "SYS_DATETIME".into()
        }
    );
    // `note` was declared DEFAULT NULL; the catalog cannot tell that from no default.
    assert_eq!(col("note").default, ColumnDefault::None);
}

#[test]
fn missing_catalog_fields_stay_distinct_from_null_and_no_default() {
    let mut source = RecordedSource::new(SERVER, "alice")
        .without_column(CatalogQuery::Attributes, "default_value")
        .without_column(CatalogQuery::Attributes, "is_nullable");
    let capture = capture(&mut source, &CaptureOptions::owners(["alice"])).unwrap();
    let parent = table(&capture.tables, "ALICE", "parent");
    for column in &parent.columns {
        assert_eq!(
            column.default,
            ColumnDefault::Unknown {
                reason: "catalog_field_missing".into()
            },
            "{}",
            column.name
        );
        assert_eq!(column.nullable, None);
    }
    assert!(parent
        .coverage
        .iter()
        .any(|n| n.path == "columns/label/default_value" && n.reason == "catalog_field_missing"));
    assert!(
        !capture.is_complete(),
        "missing fields make the capture incomplete"
    );
}

#[test]
fn ordinary_reader_gets_partial_coverage_for_other_owners() {
    let mut source = RecordedSource::new(SERVER, "bob");
    let capture = capture(&mut source, &CaptureOptions::default()).unwrap();

    assert_eq!(capture.reader.user, "BOB");
    assert!(!capture.reader.is_dba);
    let names: Vec<String> = capture.tables.iter().map(|t| t.name.to_string()).collect();
    assert_eq!(names, ["ALICE.child"], "only the granted table is visible");

    let alice = capture.owners.iter().find(|o| o.owner == "ALICE").unwrap();
    assert_eq!(
        alice.families[&Family::Table].visibility,
        Visibility::Partial
    );
    assert_eq!(
        alice.families[&Family::Table].reason.as_deref(),
        Some("privilege_filtered")
    );
    assert_eq!(
        capture.other_owners.as_ref().map(|c| c.visibility),
        Some(Visibility::Partial),
        "owners with no visible object cannot be listed"
    );
    assert!(!capture.is_complete());
}

#[test]
fn owner_scope_filters_and_owner_reading_itself_is_complete() {
    let mut source = RecordedSource::new(SERVER, "alice");
    let capture = capture(&mut source, &CaptureOptions::owners(["alice"])).unwrap();
    assert_eq!(
        capture.scope,
        OwnerScope::Owners {
            owners: vec!["ALICE".into()]
        }
    );
    assert!(capture.tables.iter().all(|t| t.name.owner == "ALICE"));
    assert_eq!(capture.owners.len(), 1);
    assert_eq!(capture.other_owners, None);
    assert!(only_function_index_is_incomplete(&capture));

    let mut source = RecordedSource::new(SERVER, "alice");
    let carol = capture_owner(&mut source, "carol");
    assert!(carol.tables.is_empty());
    assert_eq!(
        carol.owners[0].families[&Family::Table].visibility,
        Visibility::Partial,
        "an empty result for another owner is not proof of absence"
    );
}

fn capture_owner(source: &mut RecordedSource, owner: &str) -> cubrid_schema::model::Capture {
    capture(source, &CaptureOptions::owners([owner])).unwrap()
}

#[test]
fn capture_is_deterministic() {
    let first = capture(
        &mut RecordedSource::new(SERVER, "dba"),
        &CaptureOptions::default(),
    )
    .unwrap();
    let second = capture(
        &mut RecordedSource::new(SERVER, "dba"),
        &CaptureOptions::default(),
    )
    .unwrap();
    assert_eq!(first, second);
}

#[test]
fn owner_set_filled_directly_is_case_insensitive() {
    let options = CaptureOptions {
        owners: Some(std::collections::BTreeSet::from(["alice".to_string()])),
    };
    let capture = capture(&mut RecordedSource::new(SERVER, "alice"), &options).unwrap();
    assert_eq!(capture.tables.len(), 3, "alice's tables are found");
    assert_eq!(capture.owners[0].owner, "ALICE");
}

#[test]
fn missing_charset_and_inheritance_fields_are_reported() {
    let mut source = RecordedSource::new(SERVER, "alice")
        .without_column(CatalogQuery::Attributes, "charset")
        .without_column(CatalogQuery::Attributes, "from_class_name");
    let capture = capture(&mut source, &CaptureOptions::owners(["alice"])).unwrap();
    let parent = table(&capture.tables, "ALICE", "parent");
    for field in ["charset", "from_class_name"] {
        assert!(
            parent
                .coverage
                .iter()
                .any(|n| n.path == format!("columns/a/{field}")),
            "{field}"
        );
    }
}

#[test]
fn shared_and_class_attributes_are_reported_not_dropped() {
    let mut rows = RecordedSource::new(SERVER, "alice").rows(&CatalogQuery::Attributes);
    let attr_type = rows.columns.iter().position(|c| c == "attr_type").unwrap();
    let attr_name = rows.columns.iter().position(|c| c == "attr_name").unwrap();
    let class = rows.columns.iter().position(|c| c == "class_name").unwrap();
    for row in &mut rows.rows {
        if row[class] == cubrid_schema::catalog::CatalogValue::Text("parent".into())
            && row[attr_name] == cubrid_schema::catalog::CatalogValue::Text("label".into())
        {
            row[attr_type] = cubrid_schema::catalog::CatalogValue::Text("SHARED".into());
        }
    }
    let mut source = RecordedSource::new(SERVER, "alice").with_rows(CatalogQuery::Attributes, rows);
    let capture = capture(&mut source, &CaptureOptions::owners(["alice"])).unwrap();
    let parent = table(&capture.tables, "ALICE", "parent");
    assert!(parent.columns.iter().all(|c| c.name != "label"));
    assert!(parent
        .coverage
        .iter()
        .any(|n| n.path == "columns/label" && n.reason == "shared_attribute_not_captured"));
    assert!(!capture.is_complete());
}
