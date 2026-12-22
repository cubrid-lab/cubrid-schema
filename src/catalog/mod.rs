//! Read-only catalog capture.
//!
//! Capture logic is written against [`CatalogSource`], so it can be tested
//! with recorded rows. The `live` feature provides [`LiveSource`], which reads
//! a server through `cubrid-client`.
//!
//! Every query is a `SELECT` or `SHOW` statement built from constants; no
//! user-supplied text is placed in SQL. Owner filtering happens in Rust.

mod capture;
#[cfg(feature = "live")]
mod live;
pub mod show_create;

pub use capture::{capture, CaptureOptions};
#[cfg(feature = "live")]
pub use live::LiveSource;

use crate::model::QualifiedName;
use std::collections::BTreeMap;
use thiserror::Error;

/// A catalog query issued by the capture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CatalogQuery {
    /// `SELECT CURRENT_USER`.
    CurrentUser,
    /// `SELECT version()`.
    ServerVersion,
    /// User names and their groups from `db_user`.
    UserGroups,
    /// All columns of `db_class` for non-system classes.
    Classes,
    /// All columns of `db_attribute` for non-system classes.
    Attributes,
    /// All columns of `db_index` for non-system classes.
    Indexes,
    /// All columns of `db_index_key` for non-system classes.
    IndexKeys,
    /// All columns of `db_vclass` for non-system views.
    Views,
    /// All columns of `db_serial` plus the owner name.
    Serials,
    /// `SHOW CREATE TABLE` for one visible table. Used only for the
    /// foreign-key target and rules, which `db_index` lacks on 11.4.7.
    ShowCreateTable(QualifiedName),
}

impl CatalogQuery {
    /// Queries that take no argument, in capture order. Used to record
    /// fixtures from a live server.
    pub fn recordable() -> Vec<CatalogQuery> {
        vec![
            Self::CurrentUser,
            Self::ServerVersion,
            Self::UserGroups,
            Self::Classes,
            Self::Attributes,
            Self::Indexes,
            Self::IndexKeys,
            Self::Views,
            Self::Serials,
        ]
    }

    /// Stable file stem for a recorded fixture of this query.
    pub fn fixture_name(&self) -> String {
        match self {
            Self::CurrentUser => "current_user".into(),
            Self::ServerVersion => "server_version".into(),
            Self::UserGroups => "user_groups".into(),
            Self::Classes => "classes".into(),
            Self::Attributes => "attributes".into(),
            Self::Indexes => "indexes".into(),
            Self::IndexKeys => "index_keys".into(),
            Self::Views => "views".into(),
            Self::Serials => "serials".into(),
            Self::ShowCreateTable(name) => format!(
                "show_create_table/{}.{}",
                escape_file_part(&name.owner),
                escape_file_part(&name.name)
            ),
        }
    }

    /// SQL text for the query. `SELECT *` is used for catalog views so that
    /// a column missing on some server version is reported as missing
    /// instead of failing the whole query.
    pub fn sql(&self) -> String {
        match self {
            Self::CurrentUser => "SELECT CURRENT_USER AS current_user_name".into(),
            Self::ServerVersion => "SELECT version() AS server_version".into(),
            Self::UserGroups => "SELECT u.name AS user_name, g.name AS group_name \
                 FROM db_user u, TABLE(u.groups) AS t(g)"
                .into(),
            Self::Classes => "SELECT * FROM db_class WHERE is_system_class = 'NO'".into(),
            Self::Attributes => non_system("db_attribute"),
            Self::Indexes => non_system("db_index"),
            Self::IndexKeys => non_system("db_index_key"),
            Self::Views => "SELECT v.* FROM db_vclass v WHERE EXISTS (SELECT 1 FROM db_class c \
                 WHERE c.class_name = v.vclass_name AND c.owner_name = v.owner_name \
                 AND c.is_system_class = 'NO')"
                .into(),
            // `db_serial.owner` is a db_user object on 11.4.7; its name is
            // read through the path expression.
            Self::Serials => "SELECT s.owner.name AS owner_name, s.* FROM db_serial s".into(),
            Self::ShowCreateTable(name) => format!(
                "SHOW CREATE TABLE {}.{}",
                bracket(&name.owner),
                bracket(&name.name)
            ),
        }
    }
}

/// `SELECT *` from a catalog view, limited to non-system classes.
fn non_system(view: &str) -> String {
    format!(
        "SELECT v.* FROM {view} v WHERE EXISTS (SELECT 1 FROM db_class c \
         WHERE c.class_name = v.class_name AND c.owner_name = v.owner_name \
         AND c.is_system_class = 'NO')"
    )
}

/// Quote a catalog identifier with brackets. Names come from the catalog,
/// never from user input, and callers check [`is_bracketable`] first.
fn bracket(identifier: &str) -> String {
    format!("[{identifier}]")
}

/// Whether an identifier can be placed between brackets safely.
pub fn is_bracketable(identifier: &str) -> bool {
    !identifier.is_empty()
        && !identifier
            .chars()
            .any(|c| c == ']' || c == '[' || c == ';' || c.is_control())
}

fn escape_file_part(part: &str) -> String {
    part.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c.to_string()
            } else {
                format!("%{:02X}", c as u32)
            }
        })
        .collect()
}

/// A single catalog value, reduced to what capture needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CatalogValue {
    /// SQL `NULL`.
    Null,
    /// Any integer column.
    Int(i64),
    /// Any other value, as text.
    Text(String),
}

/// Rows returned by one catalog query.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rows {
    /// Column labels, compared case-insensitively.
    pub columns: Vec<String>,
    /// Row values in column order.
    pub rows: Vec<Vec<CatalogValue>>,
}

impl Rows {
    /// Build rows from column labels and values.
    pub fn new(columns: &[&str], rows: Vec<Vec<CatalogValue>>) -> Self {
        Self {
            columns: columns.iter().map(|c| c.to_string()).collect(),
            rows,
        }
    }

    /// Iterate rows with by-name access.
    pub fn iter(&self) -> impl Iterator<Item = Row<'_>> {
        let index: BTreeMap<String, usize> = self
            .columns
            .iter()
            .enumerate()
            .map(|(i, c)| (c.to_ascii_lowercase(), i))
            .collect();
        let index = std::rc::Rc::new(index);
        self.rows.iter().map(move |values| Row {
            index: index.clone(),
            values,
        })
    }

    /// Whether the result has a column with this label.
    pub fn has_column(&self, name: &str) -> bool {
        self.columns.iter().any(|c| c.eq_ignore_ascii_case(name))
    }
}

/// One row with by-name access.
#[derive(Debug, Clone)]
pub struct Row<'a> {
    index: std::rc::Rc<BTreeMap<String, usize>>,
    values: &'a [CatalogValue],
}

/// A field read from a row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Field<'a> {
    /// The query result has no such column.
    Missing,
    /// SQL `NULL`.
    Null,
    /// Integer value.
    Int(i64),
    /// Text value.
    Text(&'a str),
}

impl<'a> Row<'a> {
    /// Read a column by label.
    pub fn get(&self, name: &str) -> Field<'a> {
        match self.index.get(&name.to_ascii_lowercase()) {
            None => Field::Missing,
            Some(&i) => match self.values.get(i) {
                None => Field::Missing,
                Some(CatalogValue::Null) => Field::Null,
                Some(CatalogValue::Int(v)) => Field::Int(*v),
                Some(CatalogValue::Text(s)) => Field::Text(s.as_str()),
            },
        }
    }

    /// Read a column as text, or `None` for `NULL` or a missing column.
    pub fn text(&self, name: &str) -> Option<&'a str> {
        match self.get(name) {
            Field::Text(s) => Some(s),
            _ => None,
        }
    }

    /// Read a column as an integer, accepting numeric text.
    pub fn int(&self, name: &str) -> Option<i64> {
        match self.get(name) {
            Field::Int(v) => Some(v),
            Field::Text(s) => s.trim().parse().ok(),
            _ => None,
        }
    }

    /// Read a `YES`/`NO` column.
    pub fn yes_no(&self, name: &str) -> Option<bool> {
        match self.text(name) {
            Some(s) if s.eq_ignore_ascii_case("YES") => Some(true),
            Some(s) if s.eq_ignore_ascii_case("NO") => Some(false),
            _ => None,
        }
    }
}

/// Error raised by a catalog source.
#[derive(Debug, Error)]
#[error("{query:?} failed: {message}")]
pub struct SourceError {
    /// The query that failed.
    pub query: CatalogQuery,
    /// Driver or server message.
    pub message: String,
}

/// A source of catalog rows: a live connection or recorded fixtures.
pub trait CatalogSource {
    /// Run one catalog query.
    fn fetch(&mut self, query: &CatalogQuery) -> Result<Rows, SourceError>;
}

/// Error raised by a capture.
#[derive(Debug, Error)]
pub enum CaptureError {
    /// A catalog query failed.
    #[error(transparent)]
    Source(#[from] SourceError),
    /// The catalog returned something the capture cannot interpret.
    #[error("unexpected catalog result: {0}")]
    Unexpected(String),
}
