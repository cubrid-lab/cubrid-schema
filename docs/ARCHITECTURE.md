# Proposed architecture

The proposed Rust library separates live catalog reads from a normalized model and pure file comparison. The CLI owns credentials, files and rendering. Preserve object identity, expression text, order-sensitive key fields and coverage by owner and family. If consistent catalog capture across DDL changes cannot be demonstrated, mark capture consistency unknown. Report snapshots can contain sensitive view SQL and defaults.

## Dependencies

The `live` feature uses the synchronous `cubrid-client` crate from cubrid-rs, pinned by git revision `f2feed108a4734f404da9a732635b2aace292aaa` because it is not published on crates.io. That revision was checked against CUBRID 11.4.7 in [research 0001](research/0001-catalog-visibility.md). Building with `--no-default-features` leaves the driver out, for consumers that only read snapshots.

Capture code talks to a `CatalogSource` trait. Every query is a fixed `SELECT` statement, except `SHOW CREATE TABLE [owner].[name]`, whose bracketed names come from the catalog and are checked before use. Owner filtering happens in Rust, so no user text reaches SQL. `SHOW CREATE TABLE` is read only for foreign-key targets and rules, which `db_index` lacks on 11.4.7; a clause that cannot be read becomes a coverage note.

Avoid introducing a pool, Tokio runtime or a second protocol implementation for a single-target CLI. Still to decide: clap for argument parsing and serde/serde_json for output. Choose versions and features after checking binary size, platform coverage, security advisories, licenses and MSRV. Keep the CLI boundary inside this repository.

## Failure contract

0 for a complete capture or equivalent snapshots, 1 for confirmed drift in diff mode, 2 for input or execution failure, 3 for incomplete coverage. Errors precede partial coverage, which precedes drift.

## Decision gate

Record the first roadmap investigation in [the ADR index](adr/README.md). Preserve unknown and unsupported states throughout the pipeline.
