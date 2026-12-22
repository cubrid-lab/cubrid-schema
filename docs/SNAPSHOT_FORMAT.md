# Snapshot format, version 1

`cubrid-schema capture` writes one JSON object. Field names are stable within
a format version; a reader rejects any other `format` or `format_version`.

| Field | Meaning |
|---|---|
| `format` | Always `cubrid-schema.snapshot` |
| `format_version` | `1` |
| `capture` | Declared capture metadata: `captured_at` (UTC, RFC 3339), `tool_version`, `server_version`, `reader` (`user`, `is_dba`). Excluded from comparison. |
| `excluded_from_comparison` | Paths that comparison and equivalence ignore: `capture` and `serials[].operational` |
| `scope` | `{"kind": "all_visible"}` or `{"kind": "owners", "owners": [...]}` |
| `completeness` | `complete`, per-owner `families` (`table`, `view`, `serial`) with `visibility` `complete`, `partial`, `unsupported` or `unknown` and a `reason`, `other_owners` for all-visible scope, `unobservable` fields, `unsupported_families`, and `capture_consistency` (`unknown`) |
| `tables` | Owner-qualified `name`, `columns` in definition order, `collation`, `indexes` (kind, ordered keys, filter, foreign-key target) and per-object `coverage` notes |
| `views` | `name`, `columns`, verbatim `definition` and `coverage` |
| `serials` | `name`, structural parameters as decimal text, `auto_increment` target, `operational` (`current_value`, `started`) and `coverage` |

Ordering is stable: objects by (owner, name), columns by definition order,
indexes by name, key members by position, coverage notes by path. Two
captures of unchanged structure are equivalent: identical after removing the
excluded paths.

Unknown data type names are kept verbatim. A column default has a `state` of
`none`, `catalog_text` (with `text`) or `unknown` (with `reason`).

Snapshots can contain view SQL and default values. Treat them as sensitive.

## Diff report

`cubrid-schema diff before.json after.json` writes `{"format": "cubrid-schema.diff", "format_version": 1, "outcome": ..., "changes": [...]}`.
`outcome` is `equivalent`, `drift` or `indeterminate`. Each change has `kind`
(`added`, `removed`, `changed`, `indeterminate`), a stable `path` such as
`tables/ALICE.child/columns/qty/default` (segments escaped as in JSON
Pointer), `before`/`after` values and, for `indeterminate`, a `reason`.

Objects are matched by owner-qualified name; renames are not guessed. A
missing object is `removed` or `added` only when the other snapshot had
complete coverage of that owner and family; otherwise it is
`indeterminate` with the coverage reason (for example `privilege_filtered`
or `owner_outside_scope`). A field that either side marks as not fully
observed is `indeterminate` when it differs. Column order compares the
relative order of columns present on both sides, so adding a column is one
change. `--format text` prints one `kind path (reason)` line per change.

## DDL export

`cubrid-schema ddl snapshot.json` prints a SQL script; `--format json` prints
`{"format": "cubrid-schema.ddl", "format_version": 1, "complete": ..., "statements": [...], "warnings": [...]}`.
Each warning has `object` (a snapshot path), `part` and `reason`. In SQL
output the same warnings appear first as `-- cubrid-schema:warning {json}`
lines. The tool never connects to a database for this command and never
executes the output. See [research 0002](research/0002-ddl-export.md).

## Exit codes

| Code | `capture` | `diff` |
|---:|---|---|
| 0 | Complete capture | Equivalent snapshots |
| 1 | | Confirmed drift |
| 2 | Input or execution failure | Unreadable or incompatible input |
| 3 | Snapshot written, coverage incomplete | Indeterminate differences |

`ddl` exits 0 for a complete export, 3 when parts were left out or approximated, and 2 for an unreadable snapshot.

Errors precede incomplete coverage, which precedes drift. JSON goes to stdout
(or `--output`); explanations go to stderr.
