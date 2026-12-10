# Incremental 0.x roadmap

Each row is one independently scoped work item. Start with evidence and resolve dependencies before assigning implementation. Rank is the recommended sequence among eligible items; high priority can remain blocked.

| Rank | Work item | Priority | Size | Requires |
|---:|---|---|---|---|
| 1 | [#1](https://github.com/cubrid-lab/cubrid-schema/issues/1) — research: map versioned catalog visibility | high | M | None |
| 2 | [#2](https://github.com/cubrid-lab/cubrid-schema/issues/2) — feat: capture table and column metadata | high | M | [#1](https://github.com/cubrid-lab/cubrid-schema/issues/1) |
| 3 | [#3](https://github.com/cubrid-lab/cubrid-schema/issues/3) — feat: capture constraints and ordered index keys | medium | M | [#2](https://github.com/cubrid-lab/cubrid-schema/issues/2) |
| 4 | [#4](https://github.com/cubrid-lab/cubrid-schema/issues/4) — feat: describe view and serial definitions | medium | M | [#2](https://github.com/cubrid-lab/cubrid-schema/issues/2) |
| 5 | [#5](https://github.com/cubrid-lab/cubrid-schema/issues/5) — feat: serialize stable schema snapshots | high | M | [#2](https://github.com/cubrid-lab/cubrid-schema/issues/2) |
| 6 | [#6](https://github.com/cubrid-lab/cubrid-schema/issues/6) — feat: compare snapshots with partial visibility | medium | M | [#3](https://github.com/cubrid-lab/cubrid-schema/issues/3), [#4](https://github.com/cubrid-lab/cubrid-schema/issues/4), [#5](https://github.com/cubrid-lab/cubrid-schema/issues/5) |
| 7 | [#7](https://github.com/cubrid-lab/cubrid-schema/issues/7) — feat: export verified schema DDL | medium | L | [#3](https://github.com/cubrid-lab/cubrid-schema/issues/3), [#4](https://github.com/cubrid-lab/cubrid-schema/issues/4), [#5](https://github.com/cubrid-lab/cubrid-schema/issues/5) |
| 8 | [#8](https://github.com/cubrid-lab/cubrid-schema/issues/8) — chore: qualify schema distribution and library compatibility | medium | M | [#6](https://github.com/cubrid-lab/cubrid-schema/issues/6), [#7](https://github.com/cubrid-lab/cubrid-schema/issues/7) |

Release decisions belong to this repository. Select a small verified slice per 0.x release. No automatic migration, change application or cross-DBMS conversion. Advanced object families require separate evidence.

[Compatibility and binary qualification](docs/SUPPORT_MATRIX.md)
