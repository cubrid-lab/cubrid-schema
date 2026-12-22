# Development setup

Read the [requirements](../PRD.md) and the [roadmap](../ROADMAP.md) first.

## Offline checks

A stable Rust toolchain is enough. No database is needed:

```sh
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --all-targets
cargo test --no-default-features   # library without the live driver
```

The offline tests replay catalog rows recorded from a real server (see
[`tests/fixtures/recorded`](../tests/fixtures/recorded/README.md)).

## Live checks

Use a disposable CUBRID database only. The fixture creates the users `alice`,
`bob` and `carol` with synthetic passwords.

```sh
docker run -d --name cubrid-schema-test -e CUBRID_DB=testdb -p 33000:33000 cubrid/cubrid:11.4
# wait until `docker exec cubrid-schema-test csql -u dba testdb -c 'SELECT 1'` succeeds
CUBRID_SCHEMA_TEST_SERVER=localhost:33000/testdb cargo test --test live
```

`tests/live.rs` loads [`tests/fixtures/live`](../tests/fixtures/live/README.md)
on first use, then compares live captures with the recorded rows.

Record exact server, broker, client and OS builds with any new evidence. Keep
raw connection settings out of issue logs. See [qualification criteria](SUPPORT_MATRIX.md).
