//! Versioned JSON snapshot envelope.
//!
//! A snapshot is a capture plus declared metadata. Comparison and
//! equivalence ignore everything listed in [`EXCLUDED_FROM_COMPARISON`]:
//! the `capture` block (time, tool, server build, reader) and serial
//! operational state.

use crate::model::{
    Capture, FamilyCoverage, OwnerCoverage, OwnerScope, Reader, Serial, Table, View,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Value of the `format` field.
pub const FORMAT: &str = "cubrid-schema.snapshot";
/// Snapshot format version written by this crate. Readers accept only this
/// version; a breaking change to the layout increments it.
pub const FORMAT_VERSION: u32 = 1;
/// Parts of a snapshot that do not describe structure. Listed in every
/// snapshot so offline consumers know what to ignore.
pub const EXCLUDED_FROM_COMPARISON: [&str; 2] = ["capture", "serials[].operational"];

/// Capture consistency across catalog queries. Every capture so far is
/// `unknown`: queries run separately and consistency under concurrent DDL
/// has not been demonstrated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Consistency {
    /// Not demonstrated.
    Unknown,
}

/// Declared capture metadata, excluded from comparison.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptureMetadata {
    /// UTC time the capture finished, RFC 3339.
    pub captured_at: String,
    /// Version of this tool.
    pub tool_version: String,
    /// Server `version()`, when readable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server_version: Option<String>,
    /// The user the capture ran as.
    pub reader: Reader,
}

/// What the snapshot does and does not cover.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Completeness {
    /// `true` when every family, owner and object was fully observed.
    pub complete: bool,
    /// Per-owner, per-family visibility.
    pub owners: Vec<OwnerCoverage>,
    /// Visibility of owners not listed in `owners`, for all-visible scope.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub other_owners: Option<FamilyCoverage>,
    /// Fields the server exposes to no user.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unobservable: Vec<String>,
    /// Object families this tool does not capture.
    pub unsupported_families: Vec<String>,
    /// Consistency across catalog queries.
    pub capture_consistency: Consistency,
}

/// Families that exist in CUBRID but are not captured.
pub const UNSUPPORTED_FAMILIES: [&str; 6] = [
    "partition",
    "trigger",
    "synonym",
    "stored_procedure",
    "method",
    "grant",
];

/// A saved capture.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    /// Always [`FORMAT`].
    pub format: String,
    /// Always [`FORMAT_VERSION`] when written by this crate.
    pub format_version: u32,
    /// Declared metadata, excluded from comparison.
    pub capture: CaptureMetadata,
    /// Paths excluded from comparison.
    pub excluded_from_comparison: Vec<String>,
    /// Requested owner scope.
    pub scope: OwnerScope,
    /// Coverage.
    pub completeness: Completeness,
    /// Tables sorted by qualified name.
    pub tables: Vec<Table>,
    /// Views sorted by qualified name.
    pub views: Vec<View>,
    /// Serials sorted by qualified name.
    pub serials: Vec<Serial>,
}

/// Error reading a snapshot.
#[derive(Debug, Error)]
pub enum SnapshotError {
    /// The input is not JSON or does not match the format.
    #[error("not a valid snapshot: {0}")]
    Invalid(String),
    /// The input is a different kind of file.
    #[error("not a cubrid-schema snapshot (format is {found:?})")]
    WrongFormat {
        /// The `format` value found, if any.
        found: Option<String>,
    },
    /// The snapshot was written by an incompatible version of this tool.
    #[error(
        "snapshot format version {found} is not supported; this build reads version {}",
        FORMAT_VERSION
    )]
    IncompatibleVersion {
        /// The version found.
        found: u64,
    },
    /// Two objects in one family share a qualified name, so a comparison
    /// keyed by that name would silently keep only one of them.
    #[error(
        "snapshot has duplicate {family} {name}; each qualified name may appear only once per family"
    )]
    DuplicateObject {
        /// The object family: `table`, `view` or `serial`.
        family: &'static str,
        /// The duplicated qualified name.
        name: String,
    },
}

impl Snapshot {
    /// Wrap a capture. `captured_at` is an RFC 3339 UTC time.
    pub fn from_capture(capture: Capture, captured_at: impl Into<String>) -> Self {
        let complete = capture.is_complete();
        let mut snapshot = Snapshot {
            format: FORMAT.to_string(),
            format_version: FORMAT_VERSION,
            capture: CaptureMetadata {
                captured_at: captured_at.into(),
                tool_version: env!("CARGO_PKG_VERSION").to_string(),
                server_version: capture.server_version,
                reader: capture.reader,
            },
            excluded_from_comparison: EXCLUDED_FROM_COMPARISON
                .iter()
                .map(|s| s.to_string())
                .collect(),
            scope: capture.scope,
            completeness: Completeness {
                complete,
                owners: capture.owners,
                other_owners: capture.other_owners,
                unobservable: capture.unobservable,
                unsupported_families: UNSUPPORTED_FAMILIES.iter().map(|s| s.to_string()).collect(),
                capture_consistency: Consistency::Unknown,
            },
            tables: capture.tables,
            views: capture.views,
            serials: capture.serials,
        };
        snapshot.normalize();
        snapshot
    }

    /// Sort every list into its stable order.
    pub fn normalize(&mut self) {
        self.tables.sort_by(|a, b| a.name.cmp(&b.name));
        for table in &mut self.tables {
            table
                .columns
                .sort_by(|a, b| a.ordinal.cmp(&b.ordinal).then(a.name.cmp(&b.name)));
            table.indexes.sort_by(|a, b| a.name.cmp(&b.name));
            for index in &mut table.indexes {
                index.keys.sort_by_key(|k| k.position);
            }
            table.coverage.sort();
        }
        self.views.sort_by(|a, b| a.name.cmp(&b.name));
        for view in &mut self.views {
            view.columns
                .sort_by(|a, b| a.ordinal.cmp(&b.ordinal).then(a.name.cmp(&b.name)));
            view.coverage.sort();
        }
        self.serials.sort_by(|a, b| a.name.cmp(&b.name));
        for serial in &mut self.serials {
            serial.coverage.sort();
        }
        self.completeness
            .owners
            .sort_by(|a, b| a.owner.cmp(&b.owner));
        self.completeness.unobservable.sort();
    }

    /// Serialize as pretty JSON with a trailing newline.
    pub fn to_json(&self) -> String {
        let mut text = serde_json::to_string_pretty(self).expect("snapshot is serializable");
        text.push('\n');
        text
    }

    /// Parse a snapshot, rejecting other formats and versions.
    pub fn from_json(text: &str) -> Result<Snapshot, SnapshotError> {
        let value: serde_json::Value =
            serde_json::from_str(text).map_err(|e| SnapshotError::Invalid(e.to_string()))?;
        let format = value.get("format").and_then(|f| f.as_str());
        if format != Some(FORMAT) {
            return Err(SnapshotError::WrongFormat {
                found: format.map(str::to_string),
            });
        }
        match value.get("format_version").and_then(|v| v.as_u64()) {
            Some(v) if v == u64::from(FORMAT_VERSION) => {}
            Some(found) => return Err(SnapshotError::IncompatibleVersion { found }),
            None => {
                return Err(SnapshotError::Invalid(
                    "missing or non-integer format_version".into(),
                ))
            }
        }
        let mut snapshot: Snapshot =
            serde_json::from_value(value).map_err(|e| SnapshotError::Invalid(e.to_string()))?;
        snapshot.normalize();
        // After sorting, duplicates sit next to each other. Reject them
        // here: the diff collects each family into a map keyed by qualified
        // name, where a later duplicate would replace the earlier object
        // and hide a contradictory definition. The same object name under
        // a different owner is a different qualified name and stays valid.
        for (family, names) in [
            (
                "table",
                snapshot.tables.iter().map(|t| &t.name).collect::<Vec<_>>(),
            ),
            (
                "view",
                snapshot.views.iter().map(|v| &v.name).collect::<Vec<_>>(),
            ),
            (
                "serial",
                snapshot.serials.iter().map(|s| &s.name).collect::<Vec<_>>(),
            ),
        ] {
            for pair in names.windows(2) {
                if pair[0] == pair[1] {
                    return Err(SnapshotError::DuplicateObject {
                        family,
                        name: pair[0].to_string(),
                    });
                }
            }
        }
        Ok(snapshot)
    }

    /// The snapshot with everything in [`EXCLUDED_FROM_COMPARISON`] cleared.
    pub fn comparable(&self) -> Snapshot {
        let mut copy = self.clone();
        copy.capture = CaptureMetadata {
            captured_at: String::new(),
            tool_version: String::new(),
            server_version: None,
            reader: Reader {
                user: String::new(),
                is_dba: false,
            },
        };
        for serial in &mut copy.serials {
            serial.operational = Default::default();
        }
        copy.normalize();
        copy
    }

    /// Whether two snapshots describe the same structure and coverage.
    pub fn equivalent(&self, other: &Snapshot) -> bool {
        self.comparable() == other.comparable()
    }
}

/// Current UTC time as RFC 3339 with second precision.
pub fn now_rfc3339() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format_unix_seconds(secs)
}

/// Format seconds since the Unix epoch as `YYYY-MM-DDTHH:MM:SSZ`.
pub fn format_unix_seconds(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    // Civil-from-days (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rem / 3_600,
        rem % 3_600 / 60,
        rem % 60
    )
}

#[cfg(test)]
mod tests {
    use super::format_unix_seconds;

    #[test]
    fn formats_known_instants() {
        assert_eq!(format_unix_seconds(0), "1970-01-01T00:00:00Z");
        assert_eq!(format_unix_seconds(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(format_unix_seconds(1_798_000_000), "2026-12-23T04:26:40Z");
    }
}
