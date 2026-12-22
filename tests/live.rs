//! Live tests against a disposable CUBRID server.
//!
//! Skipped unless `CUBRID_SCHEMA_TEST_SERVER` is set to `host:port/database`
//! of a throwaway database that `dba` can log in to without a password. The
//! fixture in `tests/fixtures/live` is loaded on first use.

#![cfg(feature = "live")]

mod support;

use cubrid_client::Client;
use cubrid_schema::catalog::{capture, CaptureOptions, LiveSource};
use std::sync::Once;

const USERS: [(&str, &str); 4] = [
    ("dba", ""),
    ("alice", "alicepw"),
    ("bob", "bobpw"),
    ("carol", "carolpw"),
];

fn server() -> Option<String> {
    std::env::var("CUBRID_SCHEMA_TEST_SERVER")
        .ok()
        .filter(|s| !s.is_empty())
}

pub fn dsn(server: &str, user: &str) -> String {
    let password = USERS
        .iter()
        .find(|(u, _)| *u == user)
        .expect("fixture user")
        .1;
    format!("cubrid://{user}:{password}@{server}")
}

fn run_file(server: &str, user: &str, file: &str) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/live")
        .join(file);
    let sql = std::fs::read_to_string(&path).expect("fixture file");
    let mut client = Client::connect(&dsn(server, user)).expect("connect");
    // The fixture files contain no semicolons inside literals.
    for statement in sql.split(';').map(str::trim).filter(|s| !s.is_empty()) {
        client
            .execute(statement, &[])
            .unwrap_or_else(|e| panic!("{file}: {statement}: {e}"));
    }
    client.close().ok();
}

static LOAD: Once = Once::new();

/// Load the fixture once per database. Returns the server, or `None` to skip.
pub fn fixture_server() -> Option<String> {
    let server = server()?;
    LOAD.call_once(|| {
        let mut client = Client::connect(&dsn(&server, "dba")).expect("connect as dba");
        let loaded = client
            .query("SELECT name FROM db_user WHERE name = 'ALICE'", &[])
            .expect("query db_user")
            .len()
            == 1;
        client.close().ok();
        if !loaded {
            run_file(&server, "dba", "01-users.sql");
            run_file(&server, "alice", "02-alice.sql");
            run_file(&server, "carol", "03-carol.sql");
        }
    });
    Some(server)
}

#[test]
fn live_capture_matches_recorded_fixture_for_each_role() {
    let Some(server) = fixture_server() else {
        eprintln!("CUBRID_SCHEMA_TEST_SERVER not set; skipping");
        return;
    };
    for role in ["dba", "alice", "bob"] {
        let mut live = LiveSource::connect(&dsn(&server, role)).expect("connect");
        let mut options = CaptureOptions::owners(["alice", "carol"]);
        let mut from_server = capture(&mut live, &options).expect("live capture");
        let mut recorded = support::RecordedSource::new("cubrid-11.4.7", role);
        let mut from_fixture = capture(&mut recorded, &options).expect("recorded capture");
        // The recorded fixture pins one build; compare structure only.
        from_server.server_version = None;
        from_fixture.server_version = None;
        assert_eq!(from_server, from_fixture, "role {role}");
        options.owners = None;
        let all = capture(&mut live, &options).expect("all-visible capture");
        assert!(
            all.tables.iter().any(|t| t.name.name == "child"),
            "role {role}"
        );
        live.close().ok();
    }
}
