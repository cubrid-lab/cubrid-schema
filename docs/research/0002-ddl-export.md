# Research 0002: DDL export evidence

Work item: [#7](https://github.com/cubrid-lab/cubrid-schema/issues/7) · Server: `CUBRID 11.4.7 (11.4.7.1995-f39ab8c)` · Date: 2026-12-22

## Extraction path per family

| Family | Source in the snapshot | Exported as |
|---|---|---|
| Serial (standalone) | `db_serial` parameters | `CREATE SERIAL ... INCREMENT BY ... MINVALUE ... MAXVALUE ... [NO]CYCLE CACHE n / NOCACHE`; `START WITH` omitted (unobservable on 11.4.7, warning `serial_start_value_unobservable`) |
| Table | `db_class`, `db_attribute`, `db_index` | `CREATE TABLE [owner].[name] (...) REUSE_OID, COLLATE ...` with inline primary and unique keys; `AUTO_INCREMENT(min, increment)` from the feeding serial (warning `auto_increment_seed_from_min_value`) |
| Index | `db_index`, `db_index_key` | `CREATE INDEX` with order, `DESC`, prefix length and filter text; function keys left out (`unsupported_index_expression`) |
| Foreign key | `db_index` plus `SHOW CREATE TABLE` | `ALTER TABLE ... ADD CONSTRAINT ... FOREIGN KEY ... REFERENCES ...` after every table |
| View | `db_vclass`, `db_attribute` | `CREATE VIEW [owner].[name] (cols) AS <vclass_def>`, ordered after the views it references |

Defaults are rebuilt from catalog text only where that is unambiguous: string
types get the text back between quotes, numeric types need numeric text, and
temporal types accept only `SYS_*`/`CURRENT_*` keywords. A string default that
reads like a keyword (`USER`) is `default_ambiguous`; temporal literals, which
the catalog renders in a locale format, are `default_not_reproducible`. Either
leaves the table out. Supported types: `SMALLINT`, `INTEGER`, `BIGINT`,
`NUMERIC`, `FLOAT`, `DOUBLE`, `MONETARY`, `DATE`, `TIME`, `DATETIME`,
`TIMESTAMP`, `VARCHAR`, `CHAR`, `BIT`, `BIT VARYING`. Anything else is
`unsupported_type`.

## Comparison with `cubrid unloaddb`

`cubrid unloaddb -C -s -u dba testdb` on the fixture database produced, for
the same objects, statements with the same shape:

| Aspect | `unloaddb` | `cubrid-schema ddl` |
|---|---|---|
| Names | `[alice].[parent]` | `[alice].[parent]` |
| Column types | `character varying(20) COLLATE iso88591_bin` | `VARCHAR(20) COLLATE iso88591_bin` |
| Defaults | `DEFAULT 'none'`, `DEFAULT SYS_DATETIME` | same |
| Auto increment | `integer AUTO_INCREMENT(1, 1)` | `INTEGER AUTO_INCREMENT(1, 1)` |
| Keys | `CONSTRAINT [pk_parent] PRIMARY KEY([a], [b])` | same, inline in `CREATE TABLE` |
| Foreign keys | `ALTER CLASS ... ADD CONSTRAINT ... REFERENCES [alice].[parent] ON DELETE CASCADE ON UPDATE RESTRICT`, after all classes | `ALTER TABLE ... REFERENCES [alice].[parent] ([a], [b]) ...`, after all tables |
| Indexes | `CREATE INDEX [idx_child_qty_desc] ON [alice].[child] ([qty] DESC, [id])`, prefix `([descr] (5))`, filter `where qty>10` | same members; filter kept as catalog text `[alice.child].qty>10` |
| Function index | `( lower(y))` | left out with a warning |
| Serials | `START WITH 100` included (the utility reads internal state) | `START WITH` omitted with a warning |
| Views | `CREATE VCLASS` + `ALTER VCLASS ... ADD QUERY <same text>` | one `CREATE VIEW ... AS <same text>` |
| Users and grants | `add_user`, `GRANT` | not exported (out of scope) |
| `WITH DEDUPLICATE=0` | present | not captured, server default used |

## Isolated re-creation

Executed, not inferred:

1. Fixture export: the `alice` and `carol` objects were exported from a `dba`
   snapshot, executed as `dba` in a fresh 11.4.7 container (users created
   first), captured again and compared with `cubrid-schema diff`. The only
   difference was the function index that the export leaves out by design
   (`removed tables/ALICE.child/indexes/idx_child_lower`).
2. Automated round trip (`tests/live.rs`,
   `exported_ddl_recreates_an_equivalent_schema`): objects in
   [`ddl-roundtrip.sql`](../../tests/fixtures/live/ddl-roundtrip.sql)
   (composite primary and foreign keys, a quoted table name, a foreign-key
   cycle between two tables, a view over a view, descending, prefix and
   filtered indexes, string, numeric and `SYS_DATETIME` defaults, a `CYCLE
   CACHE` serial and an `AUTO_INCREMENT` column) are captured, exported,
   dropped, re-created from the export and captured again. The two snapshots
   are equivalent and the only warnings are the serial start value and the
   auto-increment seed.

Not verified: other server versions, non-default `DEDUPLICATE` levels,
partitioned tables, inheritance, and types outside the supported list.
