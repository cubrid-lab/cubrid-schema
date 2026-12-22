//! Record catalog query results from a live server as JSON fixtures.
//!
//! ```text
//! cargo run --example record_catalog -- <dsn> <output-dir>
//! ```
//!
//! Writes one `<query>.json` file per catalog query. The files feed the
//! offline tests in `tests/`. Only use a disposable database: the output
//! contains every visible definition.

use cubrid_schema::catalog::{CatalogQuery, CatalogSource, CatalogValue, LiveSource};
use cubrid_schema::model::QualifiedName;
use std::path::PathBuf;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let dsn = args
        .next()
        .ok_or("usage: record_catalog <dsn> <output-dir>")?;
    let dir = PathBuf::from(
        args.next()
            .ok_or("usage: record_catalog <dsn> <output-dir>")?,
    );
    std::fs::create_dir_all(&dir)?;
    let mut source = LiveSource::connect(&dsn)?;
    let mut queries = CatalogQuery::recordable();
    // SHOW CREATE TABLE for every visible table, as capture may ask for it.
    let classes = source.fetch(&CatalogQuery::Classes)?;
    for row in classes.iter() {
        if let (Some(owner), Some(name), Some("CLASS")) = (
            row.text("owner_name"),
            row.text("class_name"),
            row.text("class_type"),
        ) {
            queries.push(CatalogQuery::ShowCreateTable(QualifiedName::new(
                owner, name,
            )));
        }
    }
    for query in queries {
        let rows = source.fetch(&query)?;
        let values: Vec<String> = rows
            .rows
            .iter()
            .map(|r| {
                let row: Vec<serde_json::Value> = r
                    .iter()
                    .map(|v| match v {
                        CatalogValue::Null => serde_json::Value::Null,
                        CatalogValue::Int(i) => serde_json::Value::from(*i),
                        CatalogValue::Text(s) => serde_json::Value::from(s.as_str()),
                    })
                    .collect();
                serde_json::to_string(&row).expect("serializable row")
            })
            .collect();
        // One row per line keeps fixtures small and diffs readable.
        let text = format!(
            "{{\n\"sql\": {},\n\"columns\": {},\n\"rows\": [\n{}\n]\n}}\n",
            serde_json::to_string(&query.sql())?,
            serde_json::to_string(&rows.columns)?,
            values.join(",\n")
        );
        let path = dir.join(format!("{}.json", query.fixture_name()));
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, text)?;
        eprintln!("wrote {}", path.display());
    }
    source.close()?;
    Ok(())
}
