# cubrid-schema

**Planned · Pre-development · CUBRID Lab**

A database developer can inventory visible objects and review drift between two environments using saved snapshots. A consumer should know exactly which object families and owners were visible at capture time.

## Usage

Built from source; no release exists yet.

```sh
export CUBRID_SCHEMA_DSN='cubrid://user:password@host:33000/database'
cubrid-schema capture --owner app_owner --output before.json
```

The connection string is read from an environment variable and never printed. The capture only issues `SELECT` and `SHOW CREATE TABLE`. Exit code 0 means complete coverage, 3 means the snapshot was written but some objects were hidden or partly readable (stderr says which), 2 means failure. See the [snapshot format](docs/SNAPSHOT_FORMAT.md). Verified against CUBRID 11.4.7 only.

Read-only CUBRID schema inspection, snapshots and offline comparison for CLI and Rust consumers.

[Requirements](PRD.md) · [Development sequence](ROADMAP.md) · [Compatibility](docs/SUPPORT_MATRIX.md) · [Contribute](CONTRIBUTING.md) · [MIT license](LICENSE)
