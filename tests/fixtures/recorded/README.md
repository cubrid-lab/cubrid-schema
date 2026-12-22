# Recorded catalog rows

Rows returned by each `CatalogQuery` on a disposable server loaded with
[`tests/fixtures/live`](../live/README.md), one directory per server build and
role. The offline tests replay them through `tests/support::RecordedSource`.

| Directory | Server | Recorded |
|---|---|---|
| `cubrid-11.4.7/{dba,alice,bob}` | `CUBRID 11.4.7 (11.4.7.1995-f39ab8c)`, image `cubrid/cubrid:11.4` | 2026-12-22 |

To re-record after adding a query:

```sh
cargo run --example record_catalog -- "cubrid://bob:bobpw@localhost:33000/testdb" \
  tests/fixtures/recorded/cubrid-11.4.7/bob
```

The live test `tests/live.rs` checks that a live capture still equals the
capture from these rows.
