//! Offline comparison of two snapshots by qualified identity.
//!
//! A difference is `added`, `removed` or `changed` only when both snapshots
//! could see the part being compared. When one side could not (a hidden
//! owner, a privilege-filtered family, a partial object), the difference is
//! `indeterminate`: a privilege change can look exactly like a dropped
//! object.

use crate::exit::Status;
use crate::model::{
    Column, CoverageNote, Family, Index, OwnerScope, QualifiedName, Serial, Table, View, Visibility,
};
use crate::snapshot::Snapshot;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// Value of the `format` field of a diff report.
pub const FORMAT: &str = "cubrid-schema.diff";
/// Diff report format version.
pub const FORMAT_VERSION: u32 = 1;

/// Kind of difference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeKind {
    /// Present only in `after`, and `before` could see it.
    Added,
    /// Present only in `before`, and `after` could see it.
    Removed,
    /// Present in both with a different value.
    Changed,
    /// Different or missing, but one side could not observe it.
    Indeterminate,
}

/// One difference at a stable path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    /// Kind of difference.
    pub kind: ChangeKind,
    /// Stable path, such as `tables/ALICE.child/columns/qty/default`.
    /// Segments are escaped as in JSON Pointer (`~0` for `~`, `~1` for `/`).
    pub path: String,
    /// Value in `before`, when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<Value>,
    /// Value in `after`, when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<Value>,
    /// Reason code for an indeterminate change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// Overall outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// No differences.
    Equivalent,
    /// Confirmed differences only.
    Drift,
    /// At least one indeterminate difference.
    Indeterminate,
}

/// Result of comparing two snapshots.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffReport {
    /// Always [`FORMAT`].
    pub format: String,
    /// Always [`FORMAT_VERSION`].
    pub format_version: u32,
    /// Overall outcome.
    pub outcome: Outcome,
    /// Differences sorted by path.
    pub changes: Vec<Change>,
}

impl DiffReport {
    /// Exit status for the outcome.
    pub fn status(&self) -> Status {
        match self.outcome {
            Outcome::Equivalent => Status::Ok,
            Outcome::Drift => Status::Drift,
            Outcome::Indeterminate => Status::Incomplete,
        }
    }

    /// Count changes of one kind.
    pub fn count(&self, kind: ChangeKind) -> usize {
        self.changes.iter().filter(|c| c.kind == kind).count()
    }
}

/// Escape one path segment as in JSON Pointer.
pub fn escape_segment(segment: &str) -> String {
    segment.replace('~', "~0").replace('/', "~1")
}

fn object_path(collection: &str, name: &QualifiedName) -> String {
    format!(
        "{collection}/{}.{}",
        escape_segment(&name.owner),
        escape_segment(&name.name)
    )
}

/// Compare two snapshots. Declared capture metadata and serial operational
/// state are ignored.
pub fn diff(before: &Snapshot, after: &Snapshot) -> DiffReport {
    let mut changes = Vec::new();
    compare_objects(
        &mut changes,
        "tables",
        Family::Table,
        before,
        after,
        &before.tables,
        &after.tables,
        |t| &t.name,
        compare_table,
    );
    compare_objects(
        &mut changes,
        "views",
        Family::View,
        before,
        after,
        &before.views,
        &after.views,
        |v| &v.name,
        compare_view,
    );
    compare_objects(
        &mut changes,
        "serials",
        Family::Serial,
        before,
        after,
        &before.serials,
        &after.serials,
        |s| &s.name,
        compare_serial,
    );
    changes.sort_by(|a, b| a.path.cmp(&b.path).then(a.kind.cmp(&b.kind)));
    let outcome = if changes.iter().any(|c| c.kind == ChangeKind::Indeterminate) {
        Outcome::Indeterminate
    } else if changes.is_empty() {
        Outcome::Equivalent
    } else {
        Outcome::Drift
    };
    DiffReport {
        format: FORMAT.to_string(),
        format_version: FORMAT_VERSION,
        outcome,
        changes,
    }
}

/// Why a snapshot cannot vouch for the absence of an object, if it cannot.
fn absence_unknown(snapshot: &Snapshot, owner: &str, family: Family) -> Option<String> {
    if let OwnerScope::Owners { owners } = &snapshot.scope {
        if !owners.iter().any(|o| o == owner) {
            return Some("owner_outside_scope".into());
        }
    }
    let coverage = snapshot
        .completeness
        .owners
        .iter()
        .find(|o| o.owner == owner)
        .and_then(|o| o.families.get(&family))
        .cloned()
        .or_else(|| snapshot.completeness.other_owners.clone());
    match coverage {
        Some(c) if c.visibility == Visibility::Complete => None,
        Some(c) => Some(
            c.reason
                .unwrap_or_else(|| format!("{:?}", c.visibility).to_lowercase()),
        ),
        None => Some("coverage_unknown".into()),
    }
}

#[allow(clippy::too_many_arguments)]
fn compare_objects<T: Serialize + Covered>(
    changes: &mut Vec<Change>,
    collection: &str,
    family: Family,
    before_snapshot: &Snapshot,
    after_snapshot: &Snapshot,
    before: &[T],
    after: &[T],
    name: impl Fn(&T) -> &QualifiedName,
    compare: impl Fn(&mut Vec<Change>, &str, &T, &T, &Notes),
) {
    let before_map: BTreeMap<&QualifiedName, &T> = before.iter().map(|o| (name(o), o)).collect();
    let after_map: BTreeMap<&QualifiedName, &T> = after.iter().map(|o| (name(o), o)).collect();
    let names: BTreeSet<&QualifiedName> =
        before_map.keys().chain(after_map.keys()).copied().collect();
    for qualified in names {
        let path = object_path(collection, qualified);
        match (before_map.get(qualified), after_map.get(qualified)) {
            (Some(b), Some(a)) => {
                let notes = Notes {
                    before: b.coverage().to_vec(),
                    after: a.coverage().to_vec(),
                };
                compare(changes, &path, b, a, &notes);
            }
            (Some(b), None) => {
                let reason = absence_unknown(after_snapshot, &qualified.owner, family);
                changes.push(Change {
                    kind: if reason.is_some() {
                        ChangeKind::Indeterminate
                    } else {
                        ChangeKind::Removed
                    },
                    path,
                    before: Some(to_value(b)),
                    after: None,
                    reason,
                });
            }
            (None, Some(a)) => {
                let reason = absence_unknown(before_snapshot, &qualified.owner, family);
                changes.push(Change {
                    kind: if reason.is_some() {
                        ChangeKind::Indeterminate
                    } else {
                        ChangeKind::Added
                    },
                    path,
                    before: None,
                    after: Some(to_value(a)),
                    reason,
                });
            }
            (None, None) => unreachable!("name comes from one of the maps"),
        }
    }
}

fn to_value<T: Serialize>(value: &T) -> Value {
    serde_json::to_value(value).expect("model values serialize")
}

/// Per-object coverage notes of both sides.
struct Notes {
    before: Vec<CoverageNote>,
    after: Vec<CoverageNote>,
}

impl Notes {
    /// The reason a relative path is not fully observed on either side.
    fn reason_for(&self, relative: &str) -> Option<String> {
        self.before
            .iter()
            .chain(self.after.iter())
            .find(|n| related(&model_path(&n.path), relative))
            .map(|n| n.reason.clone())
    }
}

/// Coverage notes use catalog field names; map them to model field names.
fn model_path(note_path: &str) -> String {
    let segments: Vec<&str> = note_path.split('/').collect();
    match segments.as_slice() {
        ["columns", column, field] => {
            let field = match *field {
                "default_value" => "default",
                "is_nullable" => "nullable",
                "data_type" | "prec" | "scale" | "charset" | "collation" | "domain_class_name"
                | "domain_owner_name" => "data_type",
                "from_class_name" | "from_owner_name" => "inherited_from",
                other => other,
            };
            format!("columns/{}/{field}", escape_segment(column))
        }
        ["indexes", index, rest @ ..] => {
            let mut path = format!("indexes/{}", escape_segment(index));
            if let Some(first) = rest.first() {
                path.push('/');
                path.push_str(first);
            }
            path
        }
        _ => note_path.to_string(),
    }
}

/// Whether one path is a segment-wise prefix of the other.
fn related(a: &str, b: &str) -> bool {
    if a.is_empty() || b.is_empty() {
        return true;
    }
    let a: Vec<&str> = a.split('/').collect();
    let b: Vec<&str> = b.split('/').collect();
    a.iter().zip(b.iter()).all(|(x, y)| x == y)
}

trait Covered {
    fn coverage(&self) -> &[CoverageNote];
}
impl Covered for Table {
    fn coverage(&self) -> &[CoverageNote] {
        &self.coverage
    }
}
impl Covered for View {
    fn coverage(&self) -> &[CoverageNote] {
        &self.coverage
    }
}
impl Covered for Serial {
    fn coverage(&self) -> &[CoverageNote] {
        &self.coverage
    }
}

/// Record a field difference, or an indeterminate one when either side
/// marks the field as not fully observed.
fn field<T: Serialize + PartialEq>(
    changes: &mut Vec<Change>,
    object_path: &str,
    relative: &str,
    before: &T,
    after: &T,
    notes: &Notes,
) {
    if before == after {
        return;
    }
    let reason = notes.reason_for(relative);
    changes.push(Change {
        kind: if reason.is_some() {
            ChangeKind::Indeterminate
        } else {
            ChangeKind::Changed
        },
        path: format!("{object_path}/{relative}"),
        before: Some(to_value(before)),
        after: Some(to_value(after)),
        reason,
    });
}

fn compare_columns(
    changes: &mut Vec<Change>,
    path: &str,
    before: &[Column],
    after: &[Column],
    notes: &Notes,
) {
    let before_map: BTreeMap<&str, &Column> = before.iter().map(|c| (c.name.as_str(), c)).collect();
    let after_map: BTreeMap<&str, &Column> = after.iter().map(|c| (c.name.as_str(), c)).collect();
    for column in before
        .iter()
        .filter(|c| !after_map.contains_key(c.name.as_str()))
    {
        changes.push(Change {
            kind: ChangeKind::Removed,
            path: format!("{path}/columns/{}", escape_segment(&column.name)),
            before: Some(to_value(column)),
            after: None,
            reason: None,
        });
    }
    for column in after
        .iter()
        .filter(|c| !before_map.contains_key(c.name.as_str()))
    {
        changes.push(Change {
            kind: ChangeKind::Added,
            path: format!("{path}/columns/{}", escape_segment(&column.name)),
            before: None,
            after: Some(to_value(column)),
            reason: None,
        });
    }
    for b in before {
        let Some(a) = after_map.get(b.name.as_str()) else {
            continue;
        };
        let base = format!("columns/{}", escape_segment(&b.name));
        field(
            changes,
            path,
            &format!("{base}/data_type"),
            &b.data_type,
            &a.data_type,
            notes,
        );
        field(
            changes,
            path,
            &format!("{base}/nullable"),
            &b.nullable,
            &a.nullable,
            notes,
        );
        field(
            changes,
            path,
            &format!("{base}/default"),
            &b.default,
            &a.default,
            notes,
        );
        field(
            changes,
            path,
            &format!("{base}/inherited_from"),
            &b.inherited_from,
            &a.inherited_from,
            notes,
        );
    }
    // Relative order of the columns present on both sides. Absolute
    // ordinals are not compared, so adding a column is one change.
    let common_before: Vec<&str> = before
        .iter()
        .map(|c| c.name.as_str())
        .filter(|n| after_map.contains_key(n))
        .collect();
    let common_after: Vec<&str> = after
        .iter()
        .map(|c| c.name.as_str())
        .filter(|n| before_map.contains_key(n))
        .collect();
    field(
        changes,
        path,
        "column_order",
        &common_before,
        &common_after,
        notes,
    );
}

fn compare_indexes(
    changes: &mut Vec<Change>,
    path: &str,
    before: &[Index],
    after: &[Index],
    notes: &Notes,
) {
    let before_map: BTreeMap<&str, &Index> = before.iter().map(|i| (i.name.as_str(), i)).collect();
    let after_map: BTreeMap<&str, &Index> = after.iter().map(|i| (i.name.as_str(), i)).collect();
    let names: BTreeSet<&str> = before_map.keys().chain(after_map.keys()).copied().collect();
    for name in names {
        let base = format!("indexes/{}", escape_segment(name));
        match (before_map.get(name), after_map.get(name)) {
            (Some(b), Some(a)) => {
                field(
                    changes,
                    path,
                    &format!("{base}/kind"),
                    &b.kind,
                    &a.kind,
                    notes,
                );
                field(
                    changes,
                    path,
                    &format!("{base}/keys"),
                    &b.keys,
                    &a.keys,
                    notes,
                );
                field(
                    changes,
                    path,
                    &format!("{base}/reverse"),
                    &b.reverse,
                    &a.reverse,
                    notes,
                );
                field(
                    changes,
                    path,
                    &format!("{base}/filter"),
                    &b.filter,
                    &a.filter,
                    notes,
                );
                field(
                    changes,
                    path,
                    &format!("{base}/references"),
                    &b.references,
                    &a.references,
                    notes,
                );
            }
            (b, a) => changes.push(Change {
                kind: if b.is_some() {
                    ChangeKind::Removed
                } else {
                    ChangeKind::Added
                },
                path: format!("{path}/{base}"),
                before: b.map(to_value),
                after: a.map(to_value),
                reason: None,
            }),
        }
    }
}

fn compare_table(changes: &mut Vec<Change>, path: &str, b: &Table, a: &Table, notes: &Notes) {
    field(
        changes,
        path,
        "collation",
        &b.collation,
        &a.collation,
        notes,
    );
    if b.reuse_oid != a.reuse_oid && (b.reuse_oid.is_none() || a.reuse_oid.is_none()) {
        // Older snapshots do not record the option, so a missing value is
        // unknown rather than a confirmed change.
        changes.push(Change {
            kind: ChangeKind::Indeterminate,
            path: format!("{path}/reuse_oid"),
            before: Some(to_value(&b.reuse_oid)),
            after: Some(to_value(&a.reuse_oid)),
            reason: Some("reuse_oid_unknown".into()),
        });
    } else {
        field(
            changes,
            path,
            "reuse_oid",
            &b.reuse_oid,
            &a.reuse_oid,
            notes,
        );
    }
    compare_columns(changes, path, &b.columns, &a.columns, notes);
    compare_indexes(changes, path, &b.indexes, &a.indexes, notes);
}

fn compare_view(changes: &mut Vec<Change>, path: &str, b: &View, a: &View, notes: &Notes) {
    compare_columns(changes, path, &b.columns, &a.columns, notes);
    field(
        changes,
        path,
        "definition",
        &b.definition,
        &a.definition,
        notes,
    );
}

fn compare_serial(changes: &mut Vec<Change>, path: &str, b: &Serial, a: &Serial, notes: &Notes) {
    field(
        changes,
        path,
        "increment",
        &b.increment,
        &a.increment,
        notes,
    );
    field(
        changes,
        path,
        "min_value",
        &b.min_value,
        &a.min_value,
        notes,
    );
    field(
        changes,
        path,
        "max_value",
        &b.max_value,
        &a.max_value,
        notes,
    );
    field(
        changes,
        path,
        "start_value",
        &b.start_value,
        &a.start_value,
        notes,
    );
    field(changes, path, "cycle", &b.cycle, &a.cycle, notes);
    field(changes, path, "cache", &b.cache, &a.cache, notes);
    field(
        changes,
        path,
        "auto_increment",
        &b.auto_increment,
        &a.auto_increment,
        notes,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn note_paths_map_to_model_paths() {
        assert_eq!(
            model_path("columns/qty/default_value"),
            "columns/qty/default"
        );
        assert_eq!(model_path("columns/a b/prec"), "columns/a b/data_type");
        assert_eq!(
            model_path("indexes/idx/keys/0"),
            "indexes/idx/keys",
            "a key note covers the whole key list"
        );
        assert!(related("definition", "definition"));
        assert!(related("", "columns/x/default"));
        assert!(!related("columns/x/default", "columns/y/default"));
    }

    #[test]
    fn segments_are_escaped() {
        assert_eq!(escape_segment("a/b~c"), "a~1b~0c");
    }
}
