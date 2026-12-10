# Incremental 0.x roadmap

Each row is one independently scoped work item. Keys are planning references. Start with evidence and resolve dependencies before assigning implementation. Rank is the recommended sequence among eligible items; high priority can remain blocked.

| Rank | Work item | Priority | Size | Requires |
|---:|---|---|---|---|
| 1 | SCHEMA-01 — research: map versioned catalog visibility | high | M | None |
| 2 | SCHEMA-02 — feat: capture table and column metadata | high | M | SCHEMA-01 |
| 3 | SCHEMA-03 — feat: capture constraints and ordered index keys | medium | M | SCHEMA-02 |
| 4 | SCHEMA-04 — feat: describe view and serial definitions | medium | M | SCHEMA-02 |
| 5 | SCHEMA-05 — feat: serialize stable schema snapshots | high | M | SCHEMA-02 |
| 6 | SCHEMA-06 — feat: compare snapshots with partial visibility | medium | M | SCHEMA-03, SCHEMA-04, SCHEMA-05 |
| 7 | SCHEMA-07 — feat: export verified schema DDL | medium | L | SCHEMA-03, SCHEMA-04, SCHEMA-05 |
| 8 | SCHEMA-08 — chore: qualify schema distribution and library compatibility | medium | M | SCHEMA-06, SCHEMA-07 |

Release decisions belong to this repository. Select a small verified slice per 0.x release. No automatic migration, change application or cross-DBMS conversion. Advanced object families require separate evidence.

[Compatibility and binary qualification](docs/SUPPORT_MATRIX.md)
