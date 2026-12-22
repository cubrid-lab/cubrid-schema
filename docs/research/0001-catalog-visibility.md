# Research 0001: versioned catalog visibility

Work item: [#1](https://github.com/cubrid-lab/cubrid-schema/issues/1) · Roadmap entry SCHEMA-01 · Decision: [ADR 0001](../adr/0001-catalog-sources.md)

This page records what an ordinary, non-DBA reader can observe in the CUBRID
catalog, compared with the object owner and `dba`. Everything under
"Observed" was executed on the server named below. Everything under
"Unknown" was not.

## Environment

| Item | Value |
|---|---|
| Server build | `CUBRID 11.4.7 (11.4.7.1995-f39ab8c) (64bit release build for Linux)` |
| Image | `cubrid/cubrid:11.4` (Docker Hub), fresh container, database `testdb` |
| Date | 2026-12-22 |
| Clients | `csql` from the same image; `cubrid-client` from [cubrid-rs](https://github.com/cubrid-lab/cubrid-rs) at `f2feed108a4734f404da9a732635b2aace292aaa` |
| Fixture | [`tests/fixtures/live`](../../tests/fixtures/live/README.md) |
| Query set | [`tests/fixtures/live/probe.sql`](../../tests/fixtures/live/probe.sql), run as `dba`, `alice` (owner) and `bob` (reader with two grants) |
| Manual revision | [`cubrid-manual@fe09d04`](https://github.com/CUBRID/cubrid-manual/blob/fe09d0426be26ab70bef8bc8bbeab4a6f9cb07ba/en/sql/catalog.rst) |

Other server versions (10.2, 11.0, 11.2, 11.3) were not run: Docker Hub
refused further image pulls (HTTP 429) during this session. Their outcome is
**unknown**, not assumed equal to 11.4.7.

## Row counts by role

Rows returned by each probe query for the user objects (`owner_name <> 'DBA'`).

| Query source | `dba` | `alice` (owner) | `bob` (reader) |
|---|---:|---:|---:|
| `db_class` | 6 | 4 | 2 |
| `db_attribute` | 20 | 17 | 8 |
| `db_index` | 9 | 8 | 7 |
| `db_index_key` | 13 | 12 | 10 |
| `db_vclass` | 2 | 1 | 1 |
| `db_serial` (all owners) | 3 | 3 | 3 |
| `db_auth` | 2 | 2 | 2 |
| `db_user` groups | 3 | 3 | 3 |

## Observed

### Object families

1. **Tables and views are privilege-filtered.** `db_class`, `db_attribute`,
   `db_index`, `db_index_key` and `db_vclass` return an object only to `dba`
   members, its owner, or a holder of `SELECT` on it. `bob` sees
   `alice.child` and `alice.v_parent` and nothing of `alice.parent`,
   `alice."order item"` or anything owned by `carol`. A missing row is
   therefore not evidence that an object does not exist.
2. **Serials are not privilege-filtered.** `db_serial` returned all three
   serials, including `carol`'s, to every user. `GRANT SELECT ON <serial>`
   failed with `Unknown class "alice.s_alice"`.
3. **Ordinary readers can read group membership.** `db_user` and
   `TABLE(u.groups)` work for `bob`, so a capture can tell whether the reader
   belongs to `DBA`. `_db_*` system classes are refused
   (`SELECT is not authorized on _db_index`).
4. **View text follows view access, not base-table access.** `bob` receives
   the full `vclass_def` of `alice.v_parent` although he cannot read
   `alice.parent`. No configuration was found in which a visible view hides
   its definition; the partial case stays modelled but untested on a server.

### Missing fields compared with the manual

The 11.4.7 catalog views lack columns that the pinned manual documents:

| View | Documented but absent on 11.4.7 |
|---|---|
| `db_index` | `referential_index_class_owner_name`, `referential_index_class_name`, `referential_index_name`, `delete_rule`, `update_rule`, `referential_match_option`, `index_type`, `deduplicate_key_level`, `created_time`, `updated_time` |
| `db_serial` | `start_val`, `created_time`, `updated_time` |
| `db_class` | `statistics_strategy`, `created_time`, `updated_time`, `checked_time` |
| `db_vclass` | `created_time`, `updated_time`, `invalidated_time` |

Consequences:

- **Foreign-key targets are not in `db_index`.** A reader learns that
  `fk_child_parent` is a foreign key on `(x, y)` but not what it references.
  `SHOW CREATE TABLE alice.child` (needs `SELECT` on the table only) returns
  `FOREIGN KEY ([x], [y]) REFERENCES [alice.parent] ([a], [b]) ON DELETE CASCADE ON UPDATE RESTRICT`,
  including the owner-qualified target, for `bob` too, while
  `SHOW CREATE TABLE alice.parent` is refused for him.
- **A serial's start value is not observable** on 11.4.7 through the catalog.

### Identity and names

- Owner names are upper case (`ALICE`); object, column and index names are
  lower case. A quoted identifier keeps its characters but not its case:
  `"Order Item"("Select", "mixed Case")` is stored as `order item`
  (`select`, `mixed case`). Identity is the pair (owner, catalog name).
- `SHOW CREATE TABLE` reports the qualified name as `alice.child` (lower-case
  owner) and brackets every identifier.
- `dba` can create objects for another owner with `carol.t` or `[carol].[t]`.

### Keys and indexes

- Compound keys keep their member order through `db_index_key.key_order`
  (0-based): `pk_parent` = (`a`, `b`); `fk_child_parent` = (`x`, `y`);
  `uq_child_xy` = (`y`, `x`); `idx_child_qty_desc` = (`qty` DESC, `id` ASC).
- A function index reports `key_attr_name = NULL` and the expression in
  `func`, qualified with the table: ` lower([alice.child].[y])` (leading space
  as returned).
- A filtered index reports `filter_expression = [alice.child].qty>10`.
- A prefix index reports `key_prefix_length = 5`; other keys report `-1`.
- A prefix index on a column that belongs to a unique, primary or foreign key
  is rejected by the server.
- `status` is `NORMAL INDEX` for every fixture index.

### Columns and defaults

- `def_order` is 0-based and stable. `data_type` uses catalog names
  (`STRING` for `VARCHAR`, `SHORT` for `SMALLINT`), with `prec`/`scale`
  as integers; `charset` and `collation` are `Not applicable` for
  non-character types.
- `default_value` is catalog text, not SQL:
  - no default and `DEFAULT NULL` both give SQL `NULL`; neither the catalog
    nor `SHOW CREATE TABLE` distinguishes them, so they are one state;
  - `DEFAULT 'NULL'` (a string) gives the text `NULL`, which the manual
    describes as the rendering of a NULL default;
  - `DEFAULT 'none'` gives `none` and `DEFAULT SYS_DATETIME` gives
    `SYS_DATETIME`, so string literals and expressions look alike;
  - `DEFAULT 'it''s'` keeps the doubled quote; `DEFAULT DATE'2020-01-02'`
    becomes `01/02/2020`; `DEFAULT 1 + 2` is stored as `3`.
  `SHOW CREATE TABLE` renders literals as SQL (`DEFAULT 'none'`,
  `DEFAULT date '01/02/2020'`, `DEFAULT 1.500000e+00`).

### Driver row decoding (`cubrid-client`)

Run as `bob` through `Client::query`:

- Catalog `VARCHAR` columns decode to `Value::String`, `INTEGER` to
  `Value::Int`, SQL `NULL` to `Value::Null`.
- `NUMERIC(38,0)` serial columns decode to `Value::String`, so values beyond
  `i64` (`99999999999999999999999999999999999999`) survive intact.
- `SHOW CREATE TABLE` columns decode as `Char` metadata with string values.

### Resource limits

- `Client::query` buffers the whole result in memory and fetches until the
  server-reported total; there is no streaming API. Catalog results scale
  with visible columns and index keys, which is acceptable for a CLI but
  should be noted for very large schemas.
- Parameters are interpolated client-side with quote doubling. Capture code
  should avoid user text in SQL and filter rows in Rust instead.
- `vclass_def` and `filter_expression` are declared up to `VARCHAR(1073741823)`.
- Each catalog query runs separately under auto-commit. Consistency across
  queries during concurrent DDL was not demonstrated, so capture consistency
  is **unknown**.

## Unknown

| Item | Outcome |
|---|---|
| Any server other than 11.4.7 | Unknown: not run |
| A visible view whose definition is withheld | Unknown: not reproduced |
| `SHOW CREATE TABLE` output stability across versions | Unknown |
| Partitions, triggers, synonyms, stored procedures, inheritance, collection types | Not captured; reported as unsupported families |
| Capture consistency under concurrent DDL | Unknown |

## Answer to the work item

An ordinary reader can reliably observe, for objects it may `SELECT`:
owner-qualified names, column order, catalog type with precision and scale,
nullability, catalog default text, index membership with order, direction,
prefix length, function text and filter text, view text, and (through
`SHOW CREATE TABLE`) foreign-key targets and rules. It can observe all serial
structure for all owners except the start value. It cannot observe objects it
has no privilege on, and the catalog gives no signal that they exist, so a
non-DBA capture of another owner must be marked partial, never complete.
