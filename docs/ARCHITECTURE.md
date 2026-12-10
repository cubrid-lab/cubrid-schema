# Proposed architecture

The proposed Rust library separates live catalog reads from a normalized model and pure file comparison. The CLI owns credentials, files and rendering. Preserve object identity, expression text, order-sensitive key fields and coverage by owner and family. If consistent catalog capture across DDL changes cannot be demonstrated, mark capture consistency unknown. Report snapshots can contain sensitive view SQL and defaults.

## Dependencies under evaluation

Evaluate the synchronous cubrid-client crate from cubrid-rs. Use the public API and verify the exact revision on a disposable instance. Avoid introducing a pool, Tokio runtime or a second protocol implementation for a single-target CLI. Evaluate clap for argument parsing and serde/serde_json for output. Choose versions and features after checking binary size, platform coverage, security advisories, licenses and MSRV. Keep the CLI boundary inside this repository.

## Failure contract

0 for a complete capture or equivalent snapshots, 1 for confirmed drift in diff mode, 2 for input or execution failure, 3 for incomplete coverage. Errors precede partial coverage, which precedes drift.

## Decision gate

Record the first roadmap investigation in [the ADR index](adr/README.md). Preserve unknown and unsupported states throughout the pipeline.
