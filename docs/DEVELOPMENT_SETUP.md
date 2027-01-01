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

The tests need an empty database that you can throw away, so they use a container
of their own instead of the one that `make try` starts:

```sh
docker run -d --name cubrid-schema-test -e CUBRID_DB=testdb -p 127.0.0.1:33001:33000 cubrid/cubrid:11.4
```

If `docker run` reports that the name is taken, another run may be using that
container: stop there. Otherwise wait until this command succeeds:

```sh
docker exec cubrid-schema-test csql -u dba testdb -c 'SELECT 1'
```

Then run the tests:

```sh
CUBRID_SCHEMA_TEST_SERVER=127.0.0.1:33001/testdb cargo test --test live
```

Remove your container when you are done:

```sh
docker rm -f -v cubrid-schema-test
```

`tests/live.rs` loads [`tests/fixtures/live`](../tests/fixtures/live/README.md)
on first use, then compares live captures with the recorded rows.

Record exact server, broker, client and OS builds with any new evidence. Keep
raw connection settings out of issue logs. See [qualification criteria](SUPPORT_MATRIX.md).
