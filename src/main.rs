//! `cubrid-schema` command-line tool.
//!
//! JSON goes to stdout or `--output`; diagnostics go to stderr. Exit codes:
//! 0 complete or equivalent, 1 drift, 2 input or execution failure,
//! 3 incomplete coverage.

use clap::{Parser, Subcommand, ValueEnum};
use cubrid_schema::catalog::{capture, CaptureOptions, LiveSource};
use cubrid_schema::diff::{diff, ChangeKind, Outcome};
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
    /// Write reviewable DDL for a snapshot. Never connects to a database and
    /// never executes the DDL.
    Ddl {
        /// Snapshot file.
        snapshot: PathBuf,
        /// Output format on stdout.
        #[arg(long, value_enum, default_value = "sql")]
        format: DdlFormat,
    },
    /// Compare two snapshot files offline. Never connects to a database.
    Diff {
        /// Earlier snapshot.
        before: PathBuf,
        /// Later snapshot.
        after: PathBuf,
        /// Output format on stdout.
        #[arg(long, value_enum, default_value = "json")]
        format: Format,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum DdlFormat {
    /// SQL script; warnings are `-- cubrid-schema:warning {json}` comments.
    Sql,
    /// Statements and warnings as JSON.
    Json,
}

#[derive(Clone, Copy, ValueEnum)]
enum Format {
    /// Machine-readable report.
    Json,
    /// One line per difference.
    Text,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let status = match cli.command {
        Command::Capture {
            dsn_env,
            owners,
            output,
        } => run_capture(&dsn_env, owners, output),
        Command::Diff {
            before,
            after,
            format,
        } => run_diff(&before, &after, format),
        Command::Ddl { snapshot, format } => run_ddl(&snapshot, format),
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

fn read_snapshot(path: &std::path::Path) -> Result<Snapshot, Status> {
    let text = std::fs::read_to_string(path).map_err(|e| {
        fail(
            format!("cannot read {}: {e}", path.display()),
            "Check the path; no comparison was made.",
        )
    })?;
    Snapshot::from_json(&text).map_err(|e| {
        fail(
            format!("{}: {e}", path.display()),
            "Pass two files written by `cubrid-schema capture`; no comparison was made.",
        )
    })
}

fn run_diff(before: &std::path::Path, after: &std::path::Path, format: Format) -> Status {
    let before = match read_snapshot(before) {
        Ok(s) => s,
        Err(status) => return status,
    };
    let after = match read_snapshot(after) {
        Ok(s) => s,
        Err(status) => return status,
    };
    let report = diff(&before, &after);
    let out = match format {
        Format::Json => serde_json::to_string_pretty(&report).expect("report serializes") + "\n",
        Format::Text => report
            .changes
            .iter()
            .map(|c| {
                let kind = format!("{:?}", c.kind).to_lowercase();
                match &c.reason {
                    Some(r) => format!("{kind} {} ({r})\n", c.path),
                    None => format!("{kind} {}\n", c.path),
                }
            })
            .collect(),
    };
    if let Err(e) = std::io::stdout().lock().write_all(out.as_bytes()) {
        return fail(e, "The report could not be written.");
    }
    eprintln!(
        "{} added, {} removed, {} changed, {} indeterminate.",
        report.count(ChangeKind::Added),
        report.count(ChangeKind::Removed),
        report.count(ChangeKind::Changed),
        report.count(ChangeKind::Indeterminate)
    );
    match report.outcome {
        Outcome::Equivalent => eprintln!("The snapshots are equivalent."),
        Outcome::Drift => eprintln!("Drift confirmed: review the changes above."),
        Outcome::Indeterminate => eprintln!(
            "Some differences are indeterminate because one snapshot could not see them. Capture both environments as the owner or a DBA member to confirm."
        ),
    }
    report.status()
}

fn run_ddl(path: &std::path::Path, format: DdlFormat) -> Status {
    let snapshot = match read_snapshot(path) {
        Ok(s) => s,
        Err(status) => return status,
    };
    let export = cubrid_schema::ddl::export(&snapshot);
    let out = match format {
        DdlFormat::Sql => export.to_sql(),
        DdlFormat::Json => serde_json::to_string_pretty(&export).expect("export serializes") + "\n",
    };
    if let Err(e) = std::io::stdout().lock().write_all(out.as_bytes()) {
        return fail(e, "The DDL could not be written.");
    }
    eprintln!("{} statements exported.", export.statements.len());
    if export.complete {
        return Status::Ok;
    }
    eprintln!("The export is partial; these parts were left out or approximated:");
    for w in &export.warnings {
        let part = if w.part.is_empty() {
            String::new()
        } else {
            format!("/{}", w.part)
        };
        eprintln!("  {}{}: {}", w.object, part, w.reason);
    }
    eprintln!("Review the warnings before using the DDL; capture as the owner or a DBA member to reduce them.");
    Status::Incomplete
}
