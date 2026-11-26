//! The shell: arguments, commands, exit codes.
//! Exit: 0 clean · 1 findings above the mark · 2 usage or config error.
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::checks::finding::Finding;
use crate::engine::Error;
use crate::engine::baseline::{
    Baseline, compare, compare_floors, next_entries, next_floors, read_baseline, write_baseline,
};
use crate::engine::config::{BASELINE_FILE, CONFIG_DIR};
use crate::engine::run::{RunOptions, RunResult, run_checks};
use crate::report::{self, View};

mod args;
mod init;

pub use args::{Args, Command, Format, parse_args};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

const HELP: &str = "\
tidemark <command> [options]

  check      Gate: fail (exit 1) on any finding above the mark — new since
             the baseline, or a measured one that grew. The default command.
  report     The same run, never failing: every finding, new ones tagged.
  baseline   Lower the mark to what is left. Shrink-only; `--accept-new`
             raises it, which the baseline's diff shows a reviewer.
             With no baseline yet, records everything (adoption).
  checks     List the checks.
  init       Write a starter .tidemark/config.json and the first baseline.
             `--own-domain a.com,b.com` names the organisation's domains;
             `--force` overwrites an existing config.

  Not rebuilt yet (#61): schema, sweep, mutate, hook, and the options
  --base, --changed and --agent-hooks.

Options: --root <dir> (default: cwd) · --format text|json|sarif ·
         --output <file> · --only <id,id> · --accept-new ·
         --own-domain <a.com,b.com> · --force (init) ·
         --import <tool.sarif> (repeatable): another tool's findings, ratcheted

Exit: 0 clean · 1 findings above the mark · 2 usage or config error.
";

pub fn main(argv: &[String]) -> ExitCode {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let args = match parse_args(argv, &cwd) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("tidemark: {e}");
            return ExitCode::from(2);
        }
    };
    let code = match args.command {
        Command::Help => print(HELP),
        Command::Version => print(&format!("{VERSION}\n")),
        Command::Checks => print(&list_checks()),
        Command::Init => init::run(&args),
        Command::Check | Command::Report | Command::Baseline => gate(&args),
    };
    match code {
        Ok(c) => ExitCode::from(c),
        Err(e) => {
            eprintln!("{}", error_text(&e));
            ExitCode::from(2)
        }
    }
}

// A config, baseline or SARIF problem is the user's to fix and says so itself;
// a failed read or write is Tidemark's.
fn error_text(e: &Error) -> String {
    match e {
        Error::Io(m) => format!("tidemark: error: {m}"),
        _ => format!("tidemark: {e}"),
    }
}

fn print(body: &str) -> Result<u8, Error> {
    std::io::stdout().write_all(body.as_bytes()).map_err(|e| Error::Io(format!("stdout: {e}")))?;
    Ok(0)
}

fn list_checks() -> String {
    let pad = " ".repeat(17);
    let rows: Vec<String> = crate::checks::all()
        .iter()
        .map(|c| format!("{:<16} {}\n{pad}{}", c.id(), c.title(), c.description()))
        .collect();
    rows.join("\n\n") + "\n"
}

pub(crate) fn baseline_path(root: &Path) -> PathBuf {
    root.join(CONFIG_DIR).join(BASELINE_FILE)
}

fn emit(args: &Args, body: &str) -> Result<(), Error> {
    match &args.output {
        Some(path) => std::fs::write(path, body).map_err(|e| Error::Io(format!("{}: {e}", path.display()))),
        None => print(body).map(|_| ()),
    }
}

/// `check`, `report` and `baseline`: the run, judged against the baseline file.
fn gate(args: &Args) -> Result<u8, Error> {
    let options = RunOptions { only: args.only.clone(), imports: args.imports.clone() };
    let mut run = run_checks(&args.root, &options)?;
    let path = baseline_path(&args.root);
    let was = read_baseline(&path)?;
    let shrunk = compare(&mut run.findings, was.as_ref(), Some(&run.ran));
    let fell = compare_floors(&run.floors, was.as_ref(), Some(&run.ran));
    if args.command == Command::Baseline {
        return write_mark(args, &path, &run, was.as_ref(), fell.len());
    }
    let gating = args.command == Command::Check;
    // A count that fell is not a finding in a file; it is shown, and gates, like one.
    let mut findings: Vec<Finding> = std::mem::take(&mut run.findings);
    findings.extend(fell);
    let root = args.root.display().to_string();
    let view = View {
        root: &root,
        version: VERSION,
        files: run.files,
        findings: &findings,
        ran: &run.ran,
        waived: &run.waived,
        shrunk: shrunk.len(),
        gating,
    };
    let body = match args.format {
        Format::Text => report::text(&view),
        Format::Json => report::json(&view),
        Format::Sarif => report::sarif(&view),
    };
    emit(args, &body)?;
    Ok(u8::from(gating && findings.iter().any(Finding::is_new)))
}

/// `baseline`: lower the mark to what is left; raise it only with `--accept-new`.
fn write_mark(args: &Args, path: &Path, run: &RunResult, was: Option<&Baseline>, fell: usize) -> Result<u8, Error> {
    let ran = Some(run.ran.as_slice());
    let next = Baseline {
        entries: next_entries(&run.findings, was, args.accept_new, ran),
        floors: next_floors(&run.floors, was, args.accept_new, ran),
    };
    write_baseline(path, &next)?;
    let mut out = String::new();
    if fell > 0 && !args.accept_new {
        out.push_str(&format!(
            "tidemark: {fell} count(s) fell below their floor and were NOT lowered (use --accept-new)\n"
        ));
    }
    let fresh = run.findings.iter().filter(|f| f.is_new()).count();
    let after = next.entries.len();
    match was {
        Some(b) => {
            out.push_str(&format!("tidemark: baseline {} -> {after} entries", b.entries.len()));
            if fresh > 0 && !args.accept_new {
                out.push_str(&format!("; {fresh} new finding(s) NOT recorded (use --accept-new)"));
            }
            out.push('\n');
        }
        None => out.push_str(&format!("tidemark: baseline created with {after} entries\n")),
    }
    print(&out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_every_check() {
        let out = list_checks();
        assert!(out.starts_with("parse            Files that do not parse\n"));
        assert!(out.ends_with('\n'));
    }

    #[test]
    fn a_config_error_speaks_for_itself_and_an_io_error_says_error() {
        assert_eq!(
            error_text(&Error::Config(".tidemark/config.json: x".to_owned())),
            "tidemark: .tidemark/config.json: x"
        );
        assert_eq!(error_text(&Error::Io("disk".to_owned())), "tidemark: error: disk");
    }
}
