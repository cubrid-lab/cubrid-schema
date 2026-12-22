//! Normalized, read-only representation of captured CUBRID schema objects.
//!
//! Identity is the pair (owner, name) exactly as the catalog reports it:
//! owners are upper case and object names lower case on CUBRID 11.4.7, and
//! quoted identifiers keep their characters but not their case (see
//! `docs/research/0001-catalog-visibility.md`).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

/// An owner-qualified object name as reported by the catalog.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct QualifiedName {
    /// Owner name, for example `ALICE`.
    pub owner: String,
    /// Object name, for example `order item`.
    pub name: String,
}

impl QualifiedName {
    /// Build a qualified name from catalog text.
    pub fn new(owner: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            owner: owner.into(),
            name: name.into(),
        }
    }
}

impl fmt::Display for QualifiedName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.owner, self.name)
    }
}

/// A family of schema objects whose visibility is tracked separately.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Family {
    /// Tables (`CLASS`) with their columns.
    Table,
}

/// How much of an owner's family the reader could observe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Visibility {
    /// Every object of the family was readable.
    Complete,
    /// Some objects may be hidden by privileges.
    Partial,
    /// The family is not captured by this tool.
    Unsupported,
    /// Visibility could not be determined.
    Unknown,
}

/// Visibility of one family for one owner, with the reason when not complete.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FamilyCoverage {
    /// Observed visibility.
    pub visibility: Visibility,
    /// Machine-readable reason code when the visibility is not complete.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

impl FamilyCoverage {
    /// Complete coverage with no reason.
    pub fn complete() -> Self {
        Self {
            visibility: Visibility::Complete,
            reason: None,
        }
    }

    /// Non-complete coverage with a reason code.
    pub fn with_reason(visibility: Visibility, reason: impl Into<String>) -> Self {
        Self {
            visibility,
            reason: Some(reason.into()),
        }
    }
}

/// Coverage of every tracked family for one owner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnerCoverage {
    /// Owner name as reported by the catalog.
    pub owner: String,
    /// Per-family coverage, in stable order.
    pub families: BTreeMap<Family, FamilyCoverage>,
}

/// A note that one captured object, or one of its parts, is incomplete.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CoverageNote {
    /// Stable path of the affected part relative to its object, such as
    /// `columns/qty/default`. Empty for the whole object.
    pub path: String,
    /// Machine-readable reason code.
    pub reason: String,
}

impl CoverageNote {
    /// Build a note.
    pub fn new(path: impl Into<String>, reason: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            reason: reason.into(),
        }
    }
}

/// A column data type as reported by `db_attribute`.
///
/// The type name is kept verbatim (`STRING`, `SHORT`, ...), including names
/// this crate does not know, so unknown types survive capture and
/// serialization unchanged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataType {
    /// Catalog type name, such as `STRING` or `NUMERIC`.
    pub name: String,
    /// Precision, or `None` when the catalog did not report one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub precision: Option<i64>,
    /// Scale, or `None` when the catalog did not report one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<i64>,
    /// Character set, or `None` when not applicable or not reported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub charset: Option<String>,
    /// Collation, or `None` when not applicable or not reported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collation: Option<String>,
    /// Domain class for object types.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub domain: Option<QualifiedName>,
}

/// A column default.
///
/// `None` and `Unknown` are deliberately different: `None` means the catalog
/// reported no default, which on CUBRID 11.4.7 also covers an explicit
/// `DEFAULT NULL`; `Unknown` means the default could not be read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ColumnDefault {
    /// The catalog reports no default (SQL `NULL` in `default_value`).
    None,
    /// The catalog reports this text. It is catalog rendering, not SQL: a
    /// string literal and an expression keyword look alike, and a string
    /// default of `'NULL'` appears as `NULL`.
    CatalogText {
        /// Text exactly as returned by `db_attribute.default_value`.
        text: String,
    },
    /// The default could not be observed.
    Unknown {
        /// Machine-readable reason code.
        reason: String,
    },
}

/// A table or view column.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Column {
    /// Column name as reported by the catalog.
    pub name: String,
    /// Zero-based definition order (`def_order`).
    pub ordinal: i64,
    /// Data type.
    pub data_type: DataType,
    /// `Some(false)` for `NOT NULL`, `None` when not observable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nullable: Option<bool>,
    /// Default value.
    pub default: ColumnDefault,
    /// Super class that defines the column, for inherited columns.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inherited_from: Option<QualifiedName>,
}

/// What an index enforces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IndexKind {
    /// Primary key.
    PrimaryKey,
    /// Unique key or unique index. `db_index` does not tell them apart.
    Unique,
    /// Foreign key.
    ForeignKey,
    /// Non-unique index.
    Index,
}

/// Sort direction of an index key member.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    /// Ascending.
    Asc,
    /// Descending.
    Desc,
    /// Not reported.
    Unknown,
}

/// One member of an index key, in key order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexKey {
    /// Zero-based position in the key (`key_order`).
    pub position: i64,
    /// Column name, or `None` for an expression member.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column: Option<String>,
    /// Expression text of a function-based member, verbatim (trimmed).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expression: Option<String>,
    /// Sort direction.
    pub direction: Direction,
    /// Prefix length of a prefix index member.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefix_length: Option<i64>,
}

/// Referential action of a foreign key, as reported.
pub type ReferentialAction = String;

/// Target of a foreign key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForeignKeyTarget {
    /// Referenced table, owner-qualified.
    pub table: QualifiedName,
    /// Referenced columns, paired by position with the key columns.
    pub columns: Vec<String>,
    /// `ON DELETE` action, such as `CASCADE`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_delete: Option<ReferentialAction>,
    /// `ON UPDATE` action, such as `RESTRICT`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_update: Option<ReferentialAction>,
}

/// An index or key constraint on a table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Index {
    /// Index or constraint name.
    pub name: String,
    /// What the index enforces.
    pub kind: IndexKind,
    /// Key members in key order.
    pub keys: Vec<IndexKey>,
    /// Whether the index is a reverse index, when reported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reverse: Option<bool>,
    /// Filter condition of a filtered index, verbatim.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter: Option<String>,
    /// Foreign-key target. Always `None` for other kinds, and `None` for a
    /// foreign key whose target could not be read (see the table coverage).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub references: Option<ForeignKeyTarget>,
}

impl Index {
    /// Key columns paired with referenced columns, in key order. Empty when
    /// this is not a foreign key or the target is unknown.
    pub fn column_pairs(&self) -> Vec<(Option<&str>, &str)> {
        match &self.references {
            None => Vec::new(),
            Some(target) => self
                .keys
                .iter()
                .map(|k| k.column.as_deref())
                .zip(target.columns.iter().map(String::as_str))
                .collect(),
        }
    }
}

/// A table (`CLASS`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Table {
    /// Qualified table name.
    pub name: QualifiedName,
    /// Columns in definition order.
    pub columns: Vec<Column>,
    /// Table collation, when reported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collation: Option<String>,
    /// Keys and indexes, sorted by name.
    #[serde(default)]
    pub indexes: Vec<Index>,
    /// Parts of this table that could not be fully observed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub coverage: Vec<CoverageNote>,
}

/// The user a capture ran as.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reader {
    /// `CURRENT_USER`.
    pub user: String,
    /// Whether the reader is `DBA` or a member of the `DBA` group.
    pub is_dba: bool,
}

/// Which owners a capture was asked to read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum OwnerScope {
    /// Every owner of a visible, non-system object.
    AllVisible,
    /// Only these owners, upper-cased.
    Owners {
        /// Owner names in sorted order.
        owners: Vec<String>,
    },
}

/// Result of reading the catalog once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Capture {
    /// The user the capture ran as.
    pub reader: Reader,
    /// `version()` reported by the server, when readable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server_version: Option<String>,
    /// Requested owner scope.
    pub scope: OwnerScope,
    /// Coverage per owner, sorted by owner.
    pub owners: Vec<OwnerCoverage>,
    /// Visibility of owners that are not listed in `owners`. Only set for
    /// [`OwnerScope::AllVisible`], where an owner with no visible object
    /// cannot be named.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub other_owners: Option<FamilyCoverage>,
    /// Captured tables, sorted by qualified name.
    pub tables: Vec<Table>,
}

impl Capture {
    /// Whether every tracked family of every owner, every object and the
    /// unnamed owners are complete.
    pub fn is_complete(&self) -> bool {
        let owners_complete = self.owners.iter().all(|o| {
            o.families
                .values()
                .all(|f| f.visibility == Visibility::Complete)
        });
        let others_complete = self
            .other_owners
            .as_ref()
            .map_or(true, |f| f.visibility == Visibility::Complete);
        let objects_complete = self.tables.iter().all(|t| t.coverage.is_empty());
        owners_complete && others_complete && objects_complete
    }
}
