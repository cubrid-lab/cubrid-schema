//! Reads two snapshots, compares them and exports DDL, using only the
//! public API of `cubrid-schema` without the `live` feature.

use cubrid_schema::ddl::export;
use cubrid_schema::diff::{diff, ChangeKind};
use cubrid_schema::model::Visibility;
use cubrid_schema::snapshot::{Snapshot, FORMAT_VERSION};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let usage = "usage: cubrid-schema-consumer <before.json> <after.json>";
    let before = Snapshot::from_json(&std::fs::read_to_string(args.next().ok_or(usage)?)?)?;
    let after = Snapshot::from_json(&std::fs::read_to_string(args.next().ok_or(usage)?)?)?;
    assert_eq!(before.format_version, FORMAT_VERSION);
    let partial_owners = after
        .completeness
        .owners
        .iter()
        .filter(|o| o.families.values().any(|f| f.visibility != Visibility::Complete))
        .count();
    let report = diff(&before, &after);
    let ddl = export(&before);
    println!(
        "outcome={:?} indeterminate={} partial_owners={} statements={} warnings={}",
        report.outcome,
        report.count(ChangeKind::Indeterminate),
        partial_owners,
        ddl.statements.len(),
        ddl.warnings.len()
    );
    Ok(())
}
