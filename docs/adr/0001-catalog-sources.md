# ADR 0001: catalog sources and visibility model

State: Proposed (evidence recorded; awaiting maintainer acceptance)

## Context

[Research 0001](../research/0001-catalog-visibility.md) ran the fixture in
`tests/fixtures/live` on CUBRID 11.4.7 as `dba`, an owner and an ordinary
reader. Table-family catalog views are privilege-filtered, serials are not,
and `db_index` on 11.4.7 lacks the foreign-key target columns the manual
documents.

## Options

1. Read `_db_*` system classes. Rejected: refused to non-DBA users.
2. Read only the `db_*` catalog views. Loses foreign-key targets and rules on
   11.4.7.
3. Read the `db_*` views for structure and use `SHOW CREATE TABLE` only where
   the views have no column, today the foreign-key target and rules.
4. Use the CAS `SCHEMA_INFO` request. Not exposed by `cubrid-client` at the
   evaluated revision.

## Proposed decision

Option 3. Each captured field records its query source. Identity is
(owner as reported, object name as reported). A capture reports, per owner and
object family, one of: `complete` (reader is a `DBA` member or the owner),
`partial` (privilege-filtered), `unsupported` (family not captured) or
`unknown`. Serials are captured from `db_serial` for the requested owners; the
start value is recorded as unknown, and the current value and `started` flag
are operational data excluded from structural comparison. Capture consistency
across queries is declared unknown.

## Tradeoffs

`SHOW CREATE TABLE` text is parsed only for the foreign-key clause, so its
format is a version-sensitive dependency and parse failures become coverage
reasons, not errors. Only 11.4.7 has evidence; other versions stay unverified
in the support matrix.
