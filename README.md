# cubrid-schema

**Planned · Pre-development · CUBRID Lab**

A database developer can inventory visible objects and review drift between two environments using saved snapshots. A consumer should know exactly which object families and owners were visible at capture time.

## Intended experience

Proposed invocation for design review: `cubrid-schema diff before.json after.json --format json`. There is no installable tool or verified support target yet.

Read-only CUBRID schema inspection, snapshots and offline comparison for CLI and Rust consumers.

[Requirements](PRD.md) · [Development sequence](ROADMAP.md) · [Compatibility](docs/SUPPORT_MATRIX.md) · [Contribute](CONTRIBUTING.md) · [MIT license](LICENSE)
