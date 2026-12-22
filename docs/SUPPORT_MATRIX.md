# Compatibility and distribution

Status: pre-release. Nothing has been published, tagged or released. This
page separates what was executed from what is only built.

## Database servers

| Server | Status | Evidence |
|---|---|---|
| CUBRID 11.4.7 (11.4.7.1995-f39ab8c), image `cubrid/cubrid:11.4` | Verified for capture, diff and DDL re-creation | [Research 0001](research/0001-catalog-visibility.md), [research 0002](research/0002-ddl-export.md), live CI job, roles `dba`, owner and ordinary reader |
| Any other version | Unverified | Not run. Add it to the live CI matrix and record results before claiming support. |

Privilege levels: `dba` and an object owner give complete coverage of that
owner; any other user gives partial coverage. Client: `cubrid-client` at
cubrid-rs `f2feed108a4734f404da9a732635b2aace292aaa`.

## Rust library

| Item | Value | Evidence |
|---|---|---|
| Declared MSRV | 1.75 (`rust-version` in `Cargo.toml`) | `cargo +1.75 test --locked --all-targets` passed on 2026-12-22; CI job `MSRV 1.75` |
| Consumer build | A downstream crate using `default-features = false` builds and runs with 1.75 | [`ci/consumer`](../ci/consumer), same CI job |
| Public API docs | Build with `-D warnings` (`missing_docs` is on) | CI job `docs` |
| Snapshot readers | Format version 1; files written by 0.0.0 are kept in `tests/fixtures/snapshots/v1` and must keep reading and comparing | `tests/snapshot_compat.rs` |
| Features | `cli` (default, implies `live`), `live` (driver), none (model, snapshot, diff, DDL) | CI tests both default and `--no-default-features` |

`.cargo/config.toml` sets `incompatible-rust-versions = "fallback"`, so
`cargo update` keeps the lockfile within the MSRV. The lockfile is committed.

`cubrid-client` is a git dependency because it is not on crates.io, so this
crate cannot be published to crates.io until it is.

## Binaries

| OS | x86-64 | ARM64 |
|---|---|---|
| Linux (`*-unknown-linux-musl`, static) | **Verified on a clean host**: capture, diff and DDL ran from the archive's binary in Rocky Linux 8.10 (glibc 2.28, no Rust) against CUBRID 11.4.7 on 2026-12-22; CI job `clean host` repeats it | Built and smoke-tested offline in CI (`ubuntu-24.04-arm`) |
| macOS | Not yet built: the workflow job is defined (cross-built on `macos-latest`, not executed), but no hosted macOS runner picked it up on 2026-12-22 | Not yet built: same job, runner unavailable on 2026-12-22 |
| Windows (`*-pc-windows-msvc`) | Built and smoke-tested offline in CI (`windows-latest`) | Built and smoke-tested offline in CI (`windows-11-arm`) |

"Smoke-tested offline" means `--version`, `diff` and `ddl` on the stored v1
snapshots with the expected exit codes; no database capture was run on that
target. A glibc build made on a current Ubuntu needs glibc 2.34 and failed on
Rocky Linux 8 (`GLIBC_2.34 not found`), which is why Linux archives use musl.

Each archive (`cubrid-schema-<version>-<target>.tar.gz` or `.zip`, built by
`.github/workflows/distribution.yml`) contains the binary, `LICENSE`,
`README.md` and `THIRD_PARTY_NOTICES.txt` (crate list with licenses and each
crate's license files, from `scripts/third_party_notices.py`), with a
SHA-256 file next to it. All current dependencies are MIT, Apache-2.0,
Unlicense or Unicode-3.0 licensed. Archives are workflow artifacts only.

Before a first release: decide which targets to advertise, run capture on
each advertised non-Linux target against a reachable server, and check the
downloaded-archive launch on macOS (Gatekeeper) and Windows (SmartScreen).

During 0.x, document incompatible CLI, exit-code, JSON, and library API changes before release; use a minor increment for breaking changes and a patch for compatible fixes. Record any MSRV increase, migration guidance and the last compatible version. Review dependency updates per repository and requalify affected targets.
