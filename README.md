# cubrid-schema

**Planned · Pre-development · CUBRID Lab**

A database developer can inventory visible objects and review drift between two environments using saved snapshots. A consumer should know exactly which object families and owners were visible at capture time.

## Usage

Built from source; no release exists yet.

```sh
export CUBRID_SCHEMA_DSN='cubrid://user:password@host:33000/database'
cubrid-schema capture --owner app_owner --output before.json
# later, or against another environment
cubrid-schema capture --owner app_owner --output after.json
cubrid-schema diff before.json after.json --format text
cubrid-schema ddl after.json > after.sql   # reviewable DDL; never executed by the tool
```

The connection string is read from an environment variable and never printed. The capture only issues `SELECT` and `SHOW CREATE TABLE`. Exit code 0 means complete coverage, 3 means the snapshot was written but some objects were hidden or partly readable (stderr says which), 2 means failure. `diff` never connects to a database; it exits 0 for equivalent snapshots, 1 for confirmed drift, 3 when a difference may only reflect lost visibility, and 2 for an unreadable or incompatible file. `ddl` writes DDL for the objects whose definitions are complete and exits 3 when it left something out, listing each part as a `-- cubrid-schema:warning {json}` comment and on stderr ([evidence](docs/research/0002-ddl-export.md)). See the [snapshot format](docs/SNAPSHOT_FORMAT.md). Verified against CUBRID 11.4.7 only.

Read-only CUBRID schema inspection, snapshots and offline comparison for CLI and Rust consumers.

[Requirements](PRD.md) · [Development sequence](ROADMAP.md) · [Compatibility](docs/SUPPORT_MATRIX.md) · [Contribute](CONTRIBUTING.md) · [MIT license](LICENSE)
