use super::{CaptureError, CatalogQuery, CatalogSource, Field, Row};
use crate::model::{
    Capture, Column, ColumnDefault, CoverageNote, DataType, Family, FamilyCoverage, OwnerCoverage,
    OwnerScope, QualifiedName, Reader, Table, Visibility,
};
use std::collections::{BTreeMap, BTreeSet};

/// Reason code: the reader is neither the owner nor a `DBA` member, so
/// objects that were not granted to it are invisible.
pub(crate) const REASON_PRIVILEGE_FILTERED: &str = "privilege_filtered";
/// Reason code: a catalog column is absent on this server version.
pub(crate) const REASON_CATALOG_FIELD_MISSING: &str = "catalog_field_missing";

/// What to capture.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CaptureOptions {
    /// Owners to capture. `None` captures every owner of a visible,
    /// non-system object. Names are compared case-insensitively.
    pub owners: Option<BTreeSet<String>>,
}

impl CaptureOptions {
    /// Capture only these owners.
    pub fn owners<I, S>(owners: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        Self {
            owners: Some(
                owners
                    .into_iter()
                    .map(|o| o.as_ref().to_ascii_uppercase())
                    .collect(),
            ),
        }
    }

    fn includes(&self, owner: &str) -> bool {
        self.owners
            .as_ref()
            .map_or(true, |set| set.contains(&owner.to_ascii_uppercase()))
    }
}

/// Read tables and columns visible to the connected user.
pub fn capture(
    source: &mut dyn CatalogSource,
    options: &CaptureOptions,
) -> Result<Capture, CaptureError> {
    // Callers may fill `owners` directly; apply the case-insensitive
    // contract here, not only in the constructor.
    let normalized = CaptureOptions {
        owners: options
            .owners
            .as_ref()
            .map(|set| set.iter().map(|o| o.to_ascii_uppercase()).collect()),
    };
    let options = &normalized;
    let reader = read_reader(source)?;
    let server_version = source
        .fetch(&CatalogQuery::ServerVersion)?
        .iter()
        .next()
        .and_then(|r| r.text("server_version").map(str::to_string));

    let classes = source.fetch(&CatalogQuery::Classes)?;
    let mut tables: BTreeMap<QualifiedName, Table> = BTreeMap::new();
    for row in classes.iter() {
        let name = qualified(&row, "owner_name", "class_name")?;
        if !options.includes(&name.owner) {
            continue;
        }
        if row.text("class_type") != Some("CLASS") {
            continue;
        }
        let mut coverage = Vec::new();
        let collation = match row.get("collation") {
            Field::Text(s) => Some(s.to_string()),
            Field::Missing => {
                coverage.push(CoverageNote::new("collation", REASON_CATALOG_FIELD_MISSING));
                None
            }
            _ => None,
        };
        tables.insert(
            name.clone(),
            Table {
                name,
                columns: Vec::new(),
                collation,
                coverage,
            },
        );
    }

    let attributes = source.fetch(&CatalogQuery::Attributes)?;
    for row in attributes.iter() {
        let owner = row.text("owner_name").unwrap_or_default();
        let class = row.text("class_name").unwrap_or_default();
        let key = QualifiedName::new(owner, class);
        let Some(table) = tables.get_mut(&key) else {
            continue;
        };
        if let Some(kind) = row.text("attr_type").filter(|t| *t != "INSTANCE") {
            // Class and shared attributes are not captured; say so rather
            // than dropping them silently.
            let name = row.text("attr_name").unwrap_or_default();
            table.coverage.push(CoverageNote::new(
                format!("columns/{name}"),
                format!("{}_attribute_not_captured", kind.to_ascii_lowercase()),
            ));
            continue;
        }
        let (column, notes) = read_column(&row)?;
        table.coverage.extend(notes);
        table.columns.push(column);
    }

    let mut tables: Vec<Table> = tables.into_values().collect();
    for table in &mut tables {
        table
            .columns
            .sort_by(|a, b| a.ordinal.cmp(&b.ordinal).then(a.name.cmp(&b.name)));
        table.coverage.sort();
        table.coverage.dedup();
    }

    let scope = match &options.owners {
        None => OwnerScope::AllVisible,
        Some(set) => OwnerScope::Owners {
            owners: set.iter().cloned().collect(),
        },
    };
    let owner_names: BTreeSet<String> = match &options.owners {
        Some(set) => set.clone(),
        None => tables.iter().map(|t| t.name.owner.clone()).collect(),
    };
    let owners = owner_names
        .into_iter()
        .map(|owner| OwnerCoverage {
            families: families_for(&reader, &owner),
            owner,
        })
        .collect();
    let other_owners = match options.owners {
        Some(_) => None,
        None if reader.is_dba => Some(FamilyCoverage::complete()),
        None => Some(FamilyCoverage::with_reason(
            Visibility::Partial,
            REASON_PRIVILEGE_FILTERED,
        )),
    };

    Ok(Capture {
        reader,
        server_version,
        scope,
        owners,
        other_owners,
        tables,
    })
}

/// Coverage of each tracked family for one owner, given who is reading.
pub(crate) fn families_for(reader: &Reader, owner: &str) -> BTreeMap<Family, FamilyCoverage> {
    let sees_all = reader.is_dba || reader.user.eq_ignore_ascii_case(owner);
    let coverage = if sees_all {
        FamilyCoverage::complete()
    } else {
        FamilyCoverage::with_reason(Visibility::Partial, REASON_PRIVILEGE_FILTERED)
    };
    BTreeMap::from([(Family::Table, coverage)])
}

fn read_reader(source: &mut dyn CatalogSource) -> Result<Reader, CaptureError> {
    let rows = source.fetch(&CatalogQuery::CurrentUser)?;
    let user = rows
        .iter()
        .next()
        .and_then(|r| r.text("current_user_name").map(str::to_string))
        .ok_or_else(|| CaptureError::Unexpected("CURRENT_USER returned no row".into()))?;
    let groups = source.fetch(&CatalogQuery::UserGroups)?;
    let is_dba = user.eq_ignore_ascii_case("DBA")
        || groups.iter().any(|r| {
            r.text("user_name")
                .is_some_and(|u| u.eq_ignore_ascii_case(&user))
                && r.text("group_name")
                    .is_some_and(|g| g.eq_ignore_ascii_case("DBA"))
        });
    Ok(Reader { user, is_dba })
}

fn qualified(row: &Row<'_>, owner: &str, name: &str) -> Result<QualifiedName, CaptureError> {
    match (row.text(owner), row.text(name)) {
        (Some(o), Some(n)) => Ok(QualifiedName::new(o, n)),
        _ => Err(CaptureError::Unexpected(format!(
            "catalog row without {owner} or {name}"
        ))),
    }
}

/// `charset` and `collation` report `Not applicable` for non-character types.
fn applicable(text: Option<&str>) -> Option<String> {
    text.filter(|s| !s.eq_ignore_ascii_case("Not applicable"))
        .map(str::to_string)
}

fn read_column(row: &Row<'_>) -> Result<(Column, Vec<CoverageNote>), CaptureError> {
    let name = row
        .text("attr_name")
        .ok_or_else(|| CaptureError::Unexpected("db_attribute row without attr_name".into()))?
        .to_string();
    let ordinal = row
        .int("def_order")
        .ok_or_else(|| CaptureError::Unexpected(format!("column {name} without def_order")))?;
    let mut notes = Vec::new();
    let mut missing = |field: &str| {
        notes.push(CoverageNote::new(
            format!("columns/{name}/{field}"),
            REASON_CATALOG_FIELD_MISSING,
        ))
    };

    let type_name = match row.get("data_type") {
        Field::Text(s) => s.to_string(),
        _ => {
            missing("data_type");
            String::new()
        }
    };
    for field in [
        "prec",
        "scale",
        "is_nullable",
        "default_value",
        "charset",
        "collation",
        "domain_class_name",
        "domain_owner_name",
        "from_class_name",
        "from_owner_name",
    ] {
        if row.get(field) == Field::Missing {
            missing(field);
        }
    }
    let domain = match (row.text("domain_owner_name"), row.text("domain_class_name")) {
        (Some(o), Some(n)) => Some(QualifiedName::new(o, n)),
        _ => None,
    };
    let default = match row.get("default_value") {
        Field::Missing => ColumnDefault::Unknown {
            reason: REASON_CATALOG_FIELD_MISSING.into(),
        },
        Field::Null => ColumnDefault::None,
        Field::Text(s) => ColumnDefault::CatalogText { text: s.into() },
        Field::Int(v) => ColumnDefault::CatalogText {
            text: v.to_string(),
        },
    };
    let inherited_from = match (row.text("from_owner_name"), row.text("from_class_name")) {
        (Some(o), Some(n)) => Some(QualifiedName::new(o, n)),
        _ => None,
    };

    let column = Column {
        name: name.clone(),
        ordinal,
        data_type: DataType {
            name: type_name,
            precision: row.int("prec"),
            scale: row.int("scale"),
            charset: applicable(row.text("charset")),
            collation: applicable(row.text("collation")),
            domain,
        },
        nullable: row.yes_no("is_nullable"),
        default,
        inherited_from,
    };
    Ok((column, notes))
}
