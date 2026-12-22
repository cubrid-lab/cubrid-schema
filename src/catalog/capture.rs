use super::show_create;
use super::{is_bracketable, CaptureError, CatalogQuery, CatalogSource, Field, Row};
use crate::model::{AutoIncrementTarget, Serial, SerialState, View};
use crate::model::{
    Capture, Column, ColumnDefault, CoverageNote, DataType, Direction, Family, FamilyCoverage,
    ForeignKeyTarget, Index, IndexKey, IndexKind, OwnerCoverage, OwnerScope, QualifiedName, Reader,
    Table, Visibility,
};
use std::collections::{BTreeMap, BTreeSet};

/// Reason code: the reader is neither the owner nor a `DBA` member, so
/// objects that were not granted to it are invisible.
pub(crate) const REASON_PRIVILEGE_FILTERED: &str = "privilege_filtered";
/// Reason code: a catalog column is absent on this server version.
pub(crate) const REASON_CATALOG_FIELD_MISSING: &str = "catalog_field_missing";
/// Reason code: a foreign key references an object the reader cannot see.
pub(crate) const REASON_REFERENCED_NOT_VISIBLE: &str = "referenced_object_not_visible";
/// Reason code: an index key member is an expression this tool does not
/// interpret; its text is kept verbatim.
pub(crate) const REASON_UNSUPPORTED_INDEX_EXPRESSION: &str = "unsupported_index_expression";
/// Reason code: fewer key members were readable than `key_count` reports.
pub(crate) const REASON_INDEX_KEYS_INCOMPLETE: &str = "index_keys_incomplete";
/// Reason code: `SHOW CREATE TABLE` failed or the name cannot be quoted.
pub(crate) const REASON_SHOW_CREATE_UNAVAILABLE: &str = "show_create_table_unavailable";
/// Reason code: the view is visible but its query text is not.
pub(crate) const REASON_VIEW_DEFINITION_NOT_VISIBLE: &str = "view_definition_not_visible";
/// Reason code: the foreign-key clause could not be read.
pub(crate) const REASON_FOREIGN_KEY_UNPARSED: &str = "foreign_key_target_unparsed";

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
    let mut visible: BTreeSet<QualifiedName> = BTreeSet::new();
    let mut tables: BTreeMap<QualifiedName, Table> = BTreeMap::new();
    let mut views: BTreeMap<QualifiedName, View> = BTreeMap::new();
    for row in classes.iter() {
        let name = qualified(&row, "owner_name", "class_name")?;
        visible.insert(name.clone());
        if !options.includes(&name.owner) {
            continue;
        }
        if row.text("class_type") == Some("VCLASS") {
            views.insert(
                name.clone(),
                View {
                    name,
                    columns: Vec::new(),
                    definition: None,
                    coverage: Vec::new(),
                },
            );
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
                reuse_oid: row.yes_no("is_reuse_oid_class"),
                indexes: Vec::new(),
                coverage,
            },
        );
    }

    let attributes = source.fetch(&CatalogQuery::Attributes)?;
    for row in attributes.iter() {
        let owner = row.text("owner_name").unwrap_or_default();
        let class = row.text("class_name").unwrap_or_default();
        let key = QualifiedName::new(owner, class);
        if let Some(kind) = row.text("attr_type").filter(|t| *t != "INSTANCE") {
            // Class and shared attributes are not captured; say so rather
            // than dropping them silently.
            let note = CoverageNote::new(
                format!("columns/{}", row.text("attr_name").unwrap_or_default()),
                format!("{}_attribute_not_captured", kind.to_ascii_lowercase()),
            );
            if let Some(table) = tables.get_mut(&key) {
                table.coverage.push(note);
            } else if let Some(view) = views.get_mut(&key) {
                view.coverage.push(note);
            }
            continue;
        }
        if let Some(table) = tables.get_mut(&key) {
            let (column, notes) = read_column(&row)?;
            table.coverage.extend(notes);
            table.columns.push(column);
        } else if let Some(view) = views.get_mut(&key) {
            let (column, notes) = read_column(&row)?;
            view.coverage.extend(notes);
            view.columns.push(column);
        }
    }

    read_indexes(source, &mut tables, &visible)?;
    read_view_definitions(source, &mut views)?;
    let mut unobservable = BTreeSet::new();
    let serials = read_serials(source, options, &mut unobservable)?;

    let mut views: Vec<View> = views.into_values().collect();
    for view in &mut views {
        view.columns
            .sort_by(|a, b| a.ordinal.cmp(&b.ordinal).then(a.name.cmp(&b.name)));
        view.coverage.sort();
        view.coverage.dedup();
    }

    let mut tables: Vec<Table> = tables.into_values().collect();
    for table in &mut tables {
        table
            .columns
            .sort_by(|a, b| a.ordinal.cmp(&b.ordinal).then(a.name.cmp(&b.name)));
        table.indexes.sort_by(|a, b| a.name.cmp(&b.name));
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
        None => tables
            .iter()
            .map(|t| t.name.owner.clone())
            .chain(views.iter().map(|v| v.name.owner.clone()))
            .chain(serials.iter().map(|s| s.name.owner.clone()))
            .collect(),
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
        views,
        serials,
        unobservable: unobservable.into_iter().collect(),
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
    [Family::Table, Family::View, Family::Serial]
        .into_iter()
        .map(|family| (family, coverage.clone()))
        .collect()
}

/// Fill view text from `db_vclass`. A view whose definition row is absent or
/// `NULL` stays partial.
fn read_view_definitions(
    source: &mut dyn CatalogSource,
    views: &mut BTreeMap<QualifiedName, View>,
) -> Result<(), CaptureError> {
    if views.is_empty() {
        return Ok(());
    }
    let rows = source.fetch(&CatalogQuery::Views)?;
    let definition_column = rows.has_column("vclass_def");
    for row in rows.iter() {
        let name = qualified(&row, "owner_name", "vclass_name")?;
        if let Some(view) = views.get_mut(&name) {
            view.definition = row.text("vclass_def").map(str::to_string);
        }
    }
    for view in views.values_mut() {
        if view.definition.is_none() {
            let reason = if definition_column {
                REASON_VIEW_DEFINITION_NOT_VISIBLE
            } else {
                REASON_CATALOG_FIELD_MISSING
            };
            view.coverage.push(CoverageNote::new("definition", reason));
        }
    }
    Ok(())
}

/// Read structural serial parameters. Capture only reads `db_serial`; it
/// never calls `NEXT_VALUE` or `CURRENT_VALUE`, so no serial is advanced.
fn read_serials(
    source: &mut dyn CatalogSource,
    options: &CaptureOptions,
    unobservable: &mut BTreeSet<String>,
) -> Result<Vec<Serial>, CaptureError> {
    let rows = source.fetch(&CatalogQuery::Serials)?;
    if !rows.has_column("start_val") {
        unobservable.insert("serial.start_value".to_string());
    }
    let mut serials = Vec::new();
    for row in rows.iter() {
        let name = qualified(&row, "owner_name", "name")?;
        if !options.includes(&name.owner) {
            continue;
        }
        let mut coverage = Vec::new();
        for field in [
            "increment_val",
            "min_val",
            "max_val",
            "cyclic",
            "cached_num",
        ] {
            if row.get(field) == Field::Missing {
                coverage.push(CoverageNote::new(field, REASON_CATALOG_FIELD_MISSING));
            }
        }
        let number = |field: &str| match row.get(field) {
            Field::Text(s) => Some(s.trim().to_string()),
            Field::Int(v) => Some(v.to_string()),
            _ => None,
        };
        let auto_increment = match (row.text("class_name"), row.text("attr_name")) {
            (Some(table), Some(column)) => Some(AutoIncrementTarget {
                table: QualifiedName::new(name.owner.clone(), table),
                column: column.to_string(),
            }),
            _ => None,
        };
        serials.push(Serial {
            increment: number("increment_val"),
            min_value: number("min_val"),
            max_value: number("max_val"),
            start_value: number("start_val"),
            cycle: row.int("cyclic").map(|v| v != 0),
            cache: row.int("cached_num"),
            auto_increment,
            operational: SerialState {
                current_value: number("current_val"),
                started: row.int("started").map(|v| v != 0),
            },
            coverage,
            name,
        });
    }
    serials.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(serials)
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

fn read_indexes(
    source: &mut dyn CatalogSource,
    tables: &mut BTreeMap<QualifiedName, Table>,
    visible: &BTreeSet<QualifiedName>,
) -> Result<(), CaptureError> {
    // (table, index name) -> (index, key_count)
    let mut indexes: BTreeMap<(QualifiedName, String), (Index, Option<i64>)> = BTreeMap::new();
    for row in source.fetch(&CatalogQuery::Indexes)?.iter() {
        let table_name = qualified(&row, "owner_name", "class_name")?;
        let Some(table) = tables.get_mut(&table_name) else {
            continue;
        };
        let name = row
            .text("index_name")
            .ok_or_else(|| CaptureError::Unexpected("db_index row without index_name".into()))?
            .to_string();
        for field in ["is_primary_key", "is_foreign_key", "is_unique"] {
            if row.get(field) == Field::Missing {
                table.coverage.push(CoverageNote::new(
                    format!("indexes/{name}/kind"),
                    REASON_CATALOG_FIELD_MISSING,
                ));
            }
        }
        let kind = if row.yes_no("is_primary_key") == Some(true) {
            IndexKind::PrimaryKey
        } else if row.yes_no("is_foreign_key") == Some(true) {
            IndexKind::ForeignKey
        } else if row.yes_no("is_unique") == Some(true) {
            IndexKind::Unique
        } else {
            IndexKind::Index
        };
        let index = Index {
            name: name.clone(),
            kind,
            keys: Vec::new(),
            reverse: row.yes_no("is_reverse"),
            filter: row.text("filter_expression").map(str::to_string),
            references: None,
        };
        indexes.insert((table_name, name), (index, row.int("key_count")));
    }

    for row in source.fetch(&CatalogQuery::IndexKeys)?.iter() {
        let table_name = qualified(&row, "owner_name", "class_name")?;
        let Some(index_name) = row.text("index_name") else {
            continue;
        };
        let Some((index, _)) = indexes.get_mut(&(table_name.clone(), index_name.to_string()))
        else {
            continue;
        };
        let Some(position) = row.int("key_order") else {
            continue;
        };
        let expression = row
            .text("func")
            .map(|f| f.trim().to_string())
            .filter(|f| !f.is_empty());
        if expression.is_some() {
            if let Some(table) = tables.get_mut(&table_name) {
                table.coverage.push(CoverageNote::new(
                    format!("indexes/{index_name}/keys/{position}"),
                    REASON_UNSUPPORTED_INDEX_EXPRESSION,
                ));
            }
        }
        let direction = match row.text("asc_desc") {
            Some(d) if d.eq_ignore_ascii_case("ASC") => Direction::Asc,
            Some(d) if d.eq_ignore_ascii_case("DESC") => Direction::Desc,
            _ => Direction::Unknown,
        };
        index.keys.push(IndexKey {
            position,
            column: row.text("key_attr_name").map(str::to_string),
            expression,
            direction,
            prefix_length: row.int("key_prefix_length").filter(|&p| p > 0),
        });
    }

    let mut with_foreign_keys: BTreeSet<QualifiedName> = BTreeSet::new();
    for ((table_name, name), (mut index, key_count)) in indexes {
        index.keys.sort_by_key(|k| k.position);
        let table = tables
            .get_mut(&table_name)
            .expect("index of a captured table");
        if key_count.is_some_and(|n| n != index.keys.len() as i64) {
            table.coverage.push(CoverageNote::new(
                format!("indexes/{name}/keys"),
                REASON_INDEX_KEYS_INCOMPLETE,
            ));
        }
        if index.kind == IndexKind::ForeignKey {
            with_foreign_keys.insert(table_name.clone());
        }
        table.indexes.push(index);
    }

    for table_name in with_foreign_keys {
        let table = tables.get_mut(&table_name).expect("captured table");
        resolve_foreign_keys(source, table, visible);
    }
    Ok(())
}

/// Fill foreign-key targets from `SHOW CREATE TABLE`. Failures become
/// coverage notes on the table, never capture errors.
fn resolve_foreign_keys(
    source: &mut dyn CatalogSource,
    table: &mut Table,
    visible: &BTreeSet<QualifiedName>,
) {
    let fk_names: Vec<String> = table
        .indexes
        .iter()
        .filter(|i| i.kind == IndexKind::ForeignKey)
        .map(|i| i.name.clone())
        .collect();
    let unavailable = |table: &mut Table| {
        for name in &fk_names {
            table.coverage.push(CoverageNote::new(
                format!("indexes/{name}/references"),
                REASON_SHOW_CREATE_UNAVAILABLE,
            ));
        }
    };
    if !is_bracketable(&table.name.owner) || !is_bracketable(&table.name.name) {
        unavailable(table);
        return;
    }
    let ddl = source
        .fetch(&CatalogQuery::ShowCreateTable(table.name.clone()))
        .ok()
        .and_then(|rows| {
            rows.iter()
                .next()
                .and_then(|r| r.text("CREATE TABLE").map(str::to_string))
        });
    let Some(ddl) = ddl else {
        unavailable(table);
        return;
    };
    let (parsed, _) = show_create::foreign_keys(&ddl);
    let mut notes = Vec::new();
    for index in table
        .indexes
        .iter_mut()
        .filter(|i| i.kind == IndexKind::ForeignKey)
    {
        let path = format!("indexes/{}/references", index.name);
        let key_columns: Vec<Option<&str>> =
            index.keys.iter().map(|k| k.column.as_deref()).collect();
        let found = parsed.iter().find(|fk| {
            fk.name == index.name
                && key_columns
                    == fk
                        .columns
                        .iter()
                        .map(|c| Some(c.as_str()))
                        .collect::<Vec<_>>()
        });
        match found {
            None => notes.push(CoverageNote::new(path, REASON_FOREIGN_KEY_UNPARSED)),
            Some(fk) => {
                if !visible.contains(&fk.target) {
                    notes.push(CoverageNote::new(path, REASON_REFERENCED_NOT_VISIBLE));
                }
                index.references = Some(ForeignKeyTarget {
                    table: fk.target.clone(),
                    columns: fk.target_columns.clone(),
                    on_delete: fk.on_delete.clone(),
                    on_update: fk.on_update.clone(),
                });
            }
        }
    }
    table.coverage.extend(notes);
}
