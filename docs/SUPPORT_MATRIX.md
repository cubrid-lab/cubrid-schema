# Compatibility and distribution

Status: planned. Verified CUBRID versions, Rust MSRV and released binaries: none. Record server and broker build, privilege level and client revision for each live capability.

| OS | x86-64 | ARM64 | Evidence before publication |
|---|---|---|---|
| Windows | Unverified | Unverified | Native execution, DLL inventory, paths and Unicode |
| macOS | Unverified | Unverified | Native execution, deployment floor and downloaded archive launch |
| Linux | Unverified | Unverified | Native execution, libc baseline and dynamic library inventory |

Prefer per-target GitHub Releases archives, version and architecture in filenames, checksum, MIT text and required third-party notices. Qualify on a clean host without Rust. Record clean-host capture and offline diff per advertised target, older snapshot compatibility and a consumer build with the declared MSRV. Consider package managers only with demonstrated user demand and a named maintainer.

During 0.x, document incompatible CLI, exit-code, JSON, and library API changes before release; use a minor increment for breaking changes and a patch for compatible fixes. Record any MSRV increase, migration guidance and the last compatible version. Review dependency updates per repository and requalify affected targets.
