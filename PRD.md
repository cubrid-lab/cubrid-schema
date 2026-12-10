# Product requirements

A database developer can inventory visible objects and review drift between two environments using saved snapshots. A consumer should know exactly which object families and owners were visible at capture time.

## Planned capabilities and acceptance

### map versioned catalog visibility

Compare official catalogs with independently created owned, granted and hidden objects on disposable servers. Inspect sync driver row decoding and resource limits. Accept when the following can be observed: Record server build, role, query source, missing fields and an explicit unknown outcome for an inaccessible family. Include compound keys and owner-qualified names.

### capture table and column metadata

Define a small Rust model and read verified catalog projections, preserving owner, order, nullability, type parameters and default expressions. Accept when the following can be observed: A fixture with two owners and a quoted identifier preserves identities and ordinal positions. Missing metadata remains distinguishable from SQL NULL and no default.

### capture constraints and ordered index keys

Capture supported primary, foreign and unique keys and index members, direction and order. Qualify references by owner. Accept when the following can be observed: A composite foreign key retains column pairing and order. Hidden referenced objects and unsupported index expressions carry a coverage reason.

### describe view and serial definitions

Collect accessible view text and structural serial parameters. Treat mutable current values as operational data. Accept when the following can be observed: A view without definition privileges remains partial. Sequence use alone causes no structural change between captures. No serial is advanced.

### serialize stable schema snapshots

Expose the library capture result via a CLI and versioned JSON envelope with scope, completeness and stable ordering. Accept when the following can be observed: Repeated captures of unchanged structure are equivalent after excluding declared capture metadata. Reject incompatible format versions and preserve unknown types.

### compare snapshots with partial visibility

Compare two files offline by qualified identity. Report added, removed, changed or indeterminate with stable paths. Accept when the following can be observed: Adding a column yields one change. Lost catalog visibility yields indeterminate. Equal inputs yield no differences. CLI distinguishes drift from unreadable files.

### export verified schema DDL

Select a documented extraction path per family, preserve quoting and dependency order, report unsupported or cyclic objects explicitly. Accept when the following can be observed: Compare exported definitions with official utility output and isolated re-creation for each advertised family. Partial output carries a machine-readable warning. CLI never executes exported text.

## Automation contract under review

0 for a complete capture or equivalent snapshots, 1 for confirmed drift in diff mode, 2 for input or execution failure, 3 for incomplete coverage. Errors precede partial coverage, which precedes drift. JSON goes to stdout, operational diagnostics to stderr. Give machine fields stable names and include a format version. Explain the next user action in plain text.

## Boundaries

No automatic migration, change application or cross-DBMS conversion. Advanced object families require separate evidence.

## Official references

- [sql/catalog.rst](https://github.com/CUBRID/cubrid-manual/blob/fe09d0426be26ab70bef8bc8bbeab4a6f9cb07ba/en/sql/catalog.rst)
- [sql/datatype.rst](https://github.com/CUBRID/cubrid-manual/blob/fe09d0426be26ab70bef8bc8bbeab4a6f9cb07ba/en/sql/datatype.rst)
- [admin/migration.inc](https://github.com/CUBRID/cubrid-manual/blob/fe09d0426be26ab70bef8bc8bbeab4a6f9cb07ba/en/admin/migration.inc)

[Organization planning record](https://github.com/cubrid-lab/.github/issues/103)
