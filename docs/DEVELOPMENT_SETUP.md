# Development setup

For planning contributions, clone this repository, read the [requirements](../PRD.md) and check relative document links and issue dependencies. No Rust installation or network database is required for documentation work.

For future implementation, first record the accepted scope and dependency revisions. Select a stable Rust toolchain and record the lowest version that builds the chosen feature set. Use a disposable CUBRID database, a dedicated non-admin account and separately owned objects. Record exact server, broker, client and OS builds. Use a synthetic endpoint and ephemeral credentials. Keep raw connection settings out of issue logs. See [qualification criteria](SUPPORT_MATRIX.md).
