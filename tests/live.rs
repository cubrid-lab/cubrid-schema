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

const USERS: [(&str, &str); 5] = [
    ("dba", ""),
    ("alice", "alicepw"),
    ("bob", "bobpw"),
    ("carol", "carolpw"),
    ("erin", "erinpw"),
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
        let from_server = capture(&mut live, &options).expect("live capture");
        let mut recorded = support::RecordedSource::new("cubrid-11.4.7", role);
        let from_fixture = capture(&mut recorded, &options).expect("recorded capture");
        // The recorded fixture pins one build and other tests use serials;
        // compare structure only.
        assert_eq!(
            from_server.structure(),
            from_fixture.structure(),
            "role {role}"
        );
        options.owners = None;
        let all = capture(&mut live, &options).expect("all-visible capture");
        assert!(
            all.tables.iter().any(|t| t.name.name == "child"),
            "role {role}"
        );
        live.close().ok();
    }
}

fn serial_state(server: &str) -> Vec<Vec<String>> {
    let mut client = Client::connect(&dsn(server, "dba")).expect("connect");
    let rows = client
        .query(
            "SELECT s.owner.name, name, current_val, started FROM db_serial s ORDER BY 1, 2",
            &[],
        )
        .expect("db_serial");
    client.close().ok();
    rows.rows
        .iter()
        .map(|r| r.iter().map(|v| v.to_string()).collect())
        .collect()
}

#[test]
fn capture_advances_no_serial() {
    let Some(server) = fixture_server() else {
        return;
    };
    let _guard = SERIALS.lock().unwrap_or_else(|e| e.into_inner());
    let before = serial_state(&server);
    for role in ["dba", "alice", "bob"] {
        let mut live = LiveSource::connect(&dsn(&server, role)).expect("connect");
        capture(&mut live, &CaptureOptions::default()).expect("capture");
        live.close().ok();
    }
    assert_eq!(before, serial_state(&server));
}

#[test]
fn sequence_use_alone_is_not_a_structural_change_on_a_server() {
    let Some(server) = fixture_server() else {
        return;
    };
    let _guard = SERIALS.lock().unwrap_or_else(|e| e.into_inner());
    let options = CaptureOptions::owners(["alice"]);
    let mut live = LiveSource::connect(&dsn(&server, "alice")).expect("connect");
    let before = capture(&mut live, &options).expect("capture");
    live.close().ok();

    let mut client = Client::connect(&dsn(&server, "alice")).expect("connect");
    client
        .query("SELECT s_alice.NEXT_VALUE", &[])
        .expect("use serial");
    // A fresh key per run keeps the test repeatable on one database.
    let tag = format!(
        "seq-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
            % 1_000_000_000_000
    );
    client
        .execute(
            &format!("INSERT INTO parent (a, b) VALUES (1, '{tag}')"),
            &[],
        )
        .expect("insert parent");
    client
        .execute(
            &format!("INSERT INTO child (y, x) VALUES ('{tag}', 1)"),
            &[],
        )
        .expect("use AUTO_INCREMENT");
    client.close().ok();

    let mut live = LiveSource::connect(&dsn(&server, "alice")).expect("connect");
    let after = capture(&mut live, &options).expect("capture");
    live.close().ok();
    assert_ne!(
        before.serials, after.serials,
        "operational state should reflect the use"
    );
    assert_eq!(before.structure(), after.structure());
}

/// Serializes the tests that read or move serial values.
static SERIALS: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(feature = "cli")]
fn run_capture(server: &str, user: &str, args: &[&str]) -> (Option<i32>, String, String) {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_cubrid-schema"))
        .arg("capture")
        .args(args)
        .env("CUBRID_SCHEMA_DSN", dsn(server, user))
        .output()
        .expect("run cubrid-schema");
    (
        out.status.code(),
        String::from_utf8(out.stdout).expect("utf-8 stdout"),
        String::from_utf8(out.stderr).expect("utf-8 stderr"),
    )
}

#[cfg(feature = "cli")]
#[test]
fn cli_capture_exit_codes_follow_coverage() {
    use cubrid_schema::snapshot::Snapshot;
    let Some(server) = fixture_server() else {
        return;
    };
    let (code, stdout, _) = run_capture(&server, "dba", &["--owner", "carol"]);
    assert_eq!(code, Some(0), "dba sees all of carol");
    let first = Snapshot::from_json(&stdout).expect("valid snapshot on stdout");
    assert!(first.completeness.complete);

    let (_, again, _) = run_capture(&server, "dba", &["--owner", "carol"]);
    let second = Snapshot::from_json(&again).unwrap();
    assert!(
        first.equivalent(&second),
        "repeated captures are equivalent"
    );

    let (code, stdout, stderr) = run_capture(&server, "bob", &[]);
    assert_eq!(code, Some(3), "an ordinary reader is partial");
    assert!(
        Snapshot::from_json(&stdout).is_ok(),
        "partial snapshot still written"
    );
    assert!(stderr.contains("privilege_filtered"), "{stderr}");
    assert!(!stderr.contains("bobpw"));
}

#[cfg(feature = "cli")]
#[test]
fn cli_diff_on_live_captures_reports_drift_and_lost_visibility() {
    let Some(server) = fixture_server() else {
        return;
    };
    let dir = std::env::temp_dir().join(format!("cubrid-schema-live-diff-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let save = |name: &str, user: &str, args: &[&str]| {
        let (_, stdout, stderr) = run_capture(&server, user, args);
        assert!(!stdout.is_empty(), "{stderr}");
        let path = dir.join(name);
        std::fs::write(&path, stdout).unwrap();
        path
    };
    let diff = |a: &std::path::Path, b: &std::path::Path| {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_cubrid-schema"))
            .args(["diff", "--format", "text"])
            .arg(a)
            .arg(b)
            .output()
            .unwrap();
        (out.status.code(), String::from_utf8(out.stdout).unwrap())
    };

    // A DBA-owned table keeps this test away from the shared fixture owners.
    let mut client = Client::connect(&dsn(&server, "dba")).expect("connect");
    client
        .execute("DROP TABLE IF EXISTS drift_probe", &[])
        .unwrap();
    client
        .execute("CREATE TABLE drift_probe (id INT)", &[])
        .unwrap();
    let before = save("before.json", "dba", &["--owner", "dba"]);
    client
        .execute("ALTER TABLE drift_probe ADD COLUMN extra INT", &[])
        .unwrap();
    let after = save("after.json", "dba", &["--owner", "dba"]);
    client.execute("DROP TABLE drift_probe", &[]).unwrap();
    client.close().ok();
    assert_eq!(
        diff(&before, &after),
        (
            Some(1),
            "added tables/DBA.drift_probe/columns/extra\n".to_string()
        )
    );

    let owner = save("owner.json", "alice", &["--owner", "alice"]);
    let reader = save("reader.json", "bob", &["--owner", "alice"]);
    let (code, text) = diff(&owner, &reader);
    assert_eq!(code, Some(3), "{text}");
    assert!(
        text.contains("indeterminate tables/ALICE.parent (privilege_filtered)"),
        "{text}"
    );
    assert!(!text.contains("removed"), "{text}");
    std::fs::remove_dir_all(&dir).ok();
}

/// Drop every object erin owns: views first, then tables with their
/// constraints, then standalone serials.
fn drop_erin_objects(server: &str) {
    let mut client = Client::connect(&dsn(server, "erin")).expect("connect as erin");
    let classes = client
        .query(
            "SELECT class_name, class_type FROM db_class WHERE owner_name = 'ERIN' AND is_system_class = 'NO'",
            &[],
        )
        .expect("list erin classes");
    let mut views = Vec::new();
    let mut tables = Vec::new();
    for row in &classes.rows {
        let name = row[0].to_string();
        if row[1].to_string() == "VCLASS" {
            views.push(name);
        } else {
            tables.push(name);
        }
    }
    for view in views {
        client
            .execute(&format!("DROP VIEW [{view}]"), &[])
            .expect("drop view");
    }
    for table in tables {
        client
            .execute(&format!("DROP TABLE [{table}] CASCADE CONSTRAINTS"), &[])
            .expect("drop table");
    }
    client
        .execute("DROP SERIAL IF EXISTS s_erin", &[])
        .expect("drop serial");
    client.close().ok();
}

#[test]
fn exported_ddl_recreates_an_equivalent_schema() {
    use cubrid_schema::ddl::{export, Warning};
    use cubrid_schema::diff::{diff, Outcome};
    use cubrid_schema::snapshot::Snapshot;
    let Some(server) = fixture_server() else {
        return;
    };
    let _guard = SERIALS.lock().unwrap_or_else(|e| e.into_inner());
    let mut client = Client::connect(&dsn(&server, "dba")).expect("connect");
    let exists = client
        .query("SELECT name FROM db_user WHERE name = 'ERIN'", &[])
        .expect("db_user")
        .len()
        == 1;
    if !exists {
        client
            .execute("CREATE USER erin PASSWORD 'erinpw'", &[])
            .expect("create erin");
    }
    client.close().ok();
    drop_erin_objects(&server);
    run_file(&server, "erin", "ddl-roundtrip.sql");

    let options = CaptureOptions::owners(["erin"]);
    let snap = |server: &str| {
        let mut live = LiveSource::connect(&dsn(server, "dba")).expect("connect");
        let capture = capture(&mut live, &options).expect("capture");
        live.close().ok();
        Snapshot::from_capture(capture, "2026-12-22T00:00:00Z")
    };
    let original = snap(&server);
    assert!(original.completeness.complete, "dba sees all of erin");
    let ddl = export(&original);
    let warning = |object: &str, part: &str, reason: &str| Warning {
        object: object.into(),
        part: part.into(),
        reason: reason.into(),
    };
    assert_eq!(
        ddl.warnings,
        [
            warning(
                "serials/ERIN.s_erin",
                "start_value",
                "serial_start_value_unobservable"
            ),
            warning(
                "tables/ERIN.entry",
                "columns/id",
                "auto_increment_seed_from_min_value"
            ),
        ]
    );
    assert!(
        ddl.statements
            .iter()
            .all(|s| !s.contains("DROP ") && !s.contains("INSERT ")),
        "export only creates"
    );

    drop_erin_objects(&server);
    let mut client = Client::connect(&dsn(&server, "dba")).expect("connect");
    for statement in &ddl.statements {
        client
            .execute(statement, &[])
            .unwrap_or_else(|e| panic!("{statement}: {e}"));
    }
    client.close().ok();

    let recreated = snap(&server);
    let report = diff(&original, &recreated);
    assert_eq!(report.outcome, Outcome::Equivalent, "{:#?}", report.changes);
    assert!(
        original.equivalent(&recreated),
        "structure and coverage match"
    );
}
