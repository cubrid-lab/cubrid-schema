//! `cubrid-schema` command-line tool.
//!
//! JSON goes to stdout or `--output`; diagnostics go to stderr. Exit codes:
//! 0 complete or equivalent, 1 drift, 2 input or execution failure,
//! 3 incomplete coverage.

use clap::{Parser, Subcommand};
use cubrid_schema::catalog::{capture, CaptureOptions, LiveSource};
use cubrid_schema::exit::Status;
use cubrid_schema::model::Visibility;
use cubrid_schema::snapshot::{now_rfc3339, Snapshot};
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    name = "cubrid-schema",
    version,
    about = "Read-only CUBRID schema snapshots"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Read the catalog and write a snapshot. Only reads; never changes the database.
    Capture {
        /// Environment variable that holds the connection string
        /// `cubrid://user:password@host:port/database`. The value is never printed.
        #[arg(long, default_value = "CUBRID_SCHEMA_DSN", value_name = "VAR")]
        dsn_env: String,
        /// Capture only this owner. Repeat for several owners. Default: every owner the user can see.
        #[arg(long = "owner", value_name = "OWNER")]
        owners: Vec<String>,
        /// Write the snapshot to this file instead of stdout.
        #[arg(long, short, value_name = "FILE")]
        output: Option<PathBuf>,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let status = match cli.command {
        Command::Capture {
            dsn_env,
            owners,
            output,
        } => run_capture(&dsn_env, owners, output),
    };
    ExitCode::from(status.code())
}

fn fail(message: impl std::fmt::Display, next: &str) -> Status {
    eprintln!("error: {message}");
    eprintln!("{next}");
    Status::Error
}

fn run_capture(dsn_env: &str, owners: Vec<String>, output: Option<PathBuf>) -> Status {
    let dsn = match std::env::var(dsn_env) {
        Ok(v) if !v.is_empty() => v,
        _ => {
            return fail(
                format!("environment variable {dsn_env} is not set"),
                "Set it to cubrid://user:password@host:port/database, or pass --dsn-env NAME.",
            )
        }
    };
    let options = if owners.is_empty() {
        CaptureOptions::default()
    } else {
        CaptureOptions::owners(owners)
    };
    let mut source = match LiveSource::connect(&dsn) {
        Ok(s) => s,
        Err(e) => return fail(
            format!(
                "could not connect with the connection string in {dsn_env}: {}",
                redact(&e.to_string(), &dsn)
            ),
            "Check the host, port, database, user and password, and that the broker is running.",
        ),
    };
    let result = capture(&mut source, &options);
    source.close().ok();
    let capture = match result {
        Ok(c) => c,
        Err(e) => return fail(e, "The catalog could not be read; no snapshot was written."),
    };
    let snapshot = Snapshot::from_capture(capture, now_rfc3339());
    let json = snapshot.to_json();
    let written = match &output {
        Some(path) => std::fs::write(path, &json),
        None => std::io::stdout().lock().write_all(json.as_bytes()),
    };
    if let Err(e) = written {
        return fail(e, "The snapshot could not be written.");
    }
    if snapshot.completeness.complete {
        eprintln!(
            "Captured {} tables, {} views and {} serials; coverage is complete.",
            snapshot.tables.len(),
            snapshot.views.len(),
            snapshot.serials.len()
        );
        return Status::Ok;
    }
    report_incomplete(&snapshot);
    Status::Incomplete
}

fn report_incomplete(snapshot: &Snapshot) {
    eprintln!(
        "Snapshot written, but coverage is incomplete (reader {}).",
        snapshot.capture.reader.user
    );
    for owner in &snapshot.completeness.owners {
        for (family, coverage) in &owner.families {
            if coverage.visibility != Visibility::Complete {
                eprintln!(
                    "  owner {} {:?}: {:?} ({})",
                    owner.owner,
                    family,
                    coverage.visibility,
                    coverage.reason.as_deref().unwrap_or("no reason")
                );
            }
        }
    }
    if let Some(other) = &snapshot.completeness.other_owners {
        if other.visibility != Visibility::Complete {
            eprintln!("  other owners: {:?}", other.visibility);
        }
    }
    let notes = snapshot
        .tables
        .iter()
        .flat_map(|t| t.coverage.iter().map(move |n| (t.name.to_string(), n)))
        .chain(
            snapshot
                .views
                .iter()
                .flat_map(|v| v.coverage.iter().map(move |n| (v.name.to_string(), n))),
        )
        .chain(
            snapshot
                .serials
                .iter()
                .flat_map(|s| s.coverage.iter().map(move |n| (s.name.to_string(), n))),
        );
    for (object, note) in notes {
        eprintln!("  {object} {}: {}", note.path, note.reason);
    }
    eprintln!(
        "To capture everything, run as each object's owner or a DBA member, or limit --owner to owners you can fully read."
    );
}

/// Remove the connection string and its password from a driver message.
fn redact(message: &str, dsn: &str) -> String {
    let mut text = message.replace(dsn, "<connection string>");
    if let Ok(parsed) = cubrid_client::Dsn::parse(dsn) {
        if !parsed.password.is_empty() {
            text = text.replace(&parsed.password, "***");
        }
    }
    text
}
