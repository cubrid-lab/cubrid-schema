//! Offline catalog source backed by rows recorded with
//! `examples/record_catalog.rs`.

#![allow(dead_code)]

use cubrid_schema::catalog::{CatalogQuery, CatalogSource, CatalogValue, Rows, SourceError};
use std::path::{Path, PathBuf};

pub struct RecordedSource {
    dir: PathBuf,
    overrides: Vec<(CatalogQuery, Rows)>,
}

pub fn fixture_dir(server: &str, role: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/recorded")
        .join(server)
        .join(role)
}

impl RecordedSource {
    pub fn new(server: &str, role: &str) -> Self {
        Self {
            dir: fixture_dir(server, role),
            overrides: Vec::new(),
        }
    }

    /// Load the recorded rows for a query.
    pub fn rows(&self, query: &CatalogQuery) -> Rows {
        if let Some((_, rows)) = self.overrides.iter().find(|(q, _)| q == query) {
            return rows.clone();
        }
        let path = self.dir.join(format!("{}.json", query.fixture_name()));
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
        let json: serde_json::Value = serde_json::from_str(&text).expect("fixture JSON");
        let columns = json["columns"]
            .as_array()
            .expect("columns")
            .iter()
            .map(|c| c.as_str().expect("column label").to_string())
            .collect();
        let rows = json["rows"]
            .as_array()
            .expect("rows")
            .iter()
            .map(|row| {
                row.as_array()
                    .expect("row")
                    .iter()
                    .map(|v| match v {
                        serde_json::Value::Null => CatalogValue::Null,
                        serde_json::Value::Number(n) => {
                            CatalogValue::Int(n.as_i64().expect("integer"))
                        }
                        serde_json::Value::String(s) => CatalogValue::Text(s.clone()),
                        other => panic!("unexpected fixture value {other}"),
                    })
                    .collect()
            })
            .collect();
        Rows { columns, rows }
    }

    /// Replace the rows of one query.
    pub fn with_rows(mut self, query: CatalogQuery, rows: Rows) -> Self {
        self.overrides.retain(|(q, _)| q != &query);
        self.overrides.push((query, rows));
        self
    }

    /// Remove one column from the recorded rows of a query, as an older or
    /// newer server without that catalog column would return them.
    pub fn without_column(self, query: CatalogQuery, column: &str) -> Self {
        let mut rows = self.rows(&query);
        let idx = rows
            .columns
            .iter()
            .position(|c| c == column)
            .unwrap_or_else(|| panic!("no column {column}"));
        rows.columns.remove(idx);
        for row in &mut rows.rows {
            row.remove(idx);
        }
        self.with_rows(query, rows)
    }
}

impl CatalogSource for RecordedSource {
    fn fetch(&mut self, query: &CatalogQuery) -> Result<Rows, SourceError> {
        let recorded = self
            .dir
            .join(format!("{}.json", query.fixture_name()))
            .exists();
        if !recorded && !self.overrides.iter().any(|(q, _)| q == query) {
            // The server refused or the recording has no such query.
            return Err(SourceError {
                query: query.clone(),
                message: "not recorded".into(),
            });
        }
        Ok(self.rows(query))
    }
}
