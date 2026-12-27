//! The shell: arguments, commands, exit codes.
//! Exit: 0 clean · 1 findings above the mark (or, strict, a mark not
//! lowered) · 2 usage or config error.
use std::collections::BTreeSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::checks::finding::Finding;
use crate::engine::Error;
use crate::engine::baseline::moves::Carried;
use crate::engine::baseline::{
    Baseline, compare, compare_floors, next_entries, next_floors, read_baseline, write_baseline,
};
use crate::engine::config::{BASELINE_FILE, CONFIG_DIR, load_config};
use crate::engine::run::{RunOptions, RunResult, Tree, run_with};
use crate::git;
use crate::report::plural;
use crate::report::{self, Mark, View};

mod ages;
mod args;
mod base;
mod drift;
mod explain;
mod help;
mod hook;
mod impact;
mod init;
mod mcp;
mod merge;
mod mutate;
mod nearest;
mod origin;
mod overview;
mod renames;
mod schema;
mod since;

pub use args::{Args, Command, Format, parse_args};
use help::say;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The commands that read arguments of their own; None for the others.
fn with_own_arguments(argv: &[String], cwd: &Path) -> Option<ExitCode> {
    let (command, rest) = argv.split_first()?;
    Some(match command.as_str() {
        "explain" => explain::main(rest),
        "mutate" => mutate::main(rest, cwd),
        "hook" => hook::main(rest, cwd),
        "impact" => impact::main(rest, cwd),
        "mcp" => mcp::main(rest, cwd),
        "merge-baseline" => merge::main(rest),
        "overview" => overview::main(rest, cwd),
        _ => return None,
    })
}

pub fn main(argv: &[String]) -> ExitCode {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    if let Some(code) = with_own_arguments(argv, &cwd) {
        return code;
    }
    let args = match parse_args(argv, &cwd) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("tidemark: {e}");
            return ExitCode::from(2);
        }
    };
    let code = match args.command {
        Command::Help => say(help::HELP),
        Command::Version => say(&format!("{VERSION}\n")),
        Command::Checks => say(&list_checks()),
        Command::Schema => say(&schema::text()),
        Command::Languages => say(&crate::engine::languages::table()),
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

/// A command with arguments of its own, report-only: its usage on `--help`,
/// else its run; exit 2 on a usage, config or git error, never 1.
fn own_command<A>(
    parsed: Result<A, String>,
    usage: &str,
    help: fn(&A) -> bool,
    run: impl Fn(&A) -> Result<(), Error>,
) -> ExitCode {
    let args = match parsed {
        Ok(a) => a,
        Err(e) => {
            eprintln!("tidemark: {e}");
            return ExitCode::from(2);
        }
    };
    if help(&args) {
        return said(usage);
    }
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{}", error_text(&e));
            ExitCode::from(2)
        }
    }
}

/// `body` on stdout, and the exit code of having said it.
fn said(body: &str) -> ExitCode {
    match say(body) {
        Ok(code) => ExitCode::from(code),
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
    write_out(args.output.as_deref(), body)
}

/// `body` to the file `--output` names, else to stdout.
fn write_out(output: Option<&Path>, body: &str) -> Result<(), Error> {
    match output {
        Some(path) => std::fs::write(path, body).map_err(|e| Error::Io(format!("{}: {e}", path.display()))),
        None => print(body).map(|_| ()),
    }
}

/// `check`, `report` and `baseline`: the run, judged against the baseline file.
fn gate(args: &Args) -> Result<u8, Error> {
    // A large repository takes a while and the report comes only at the end:
    // say it started, to a person at a terminal, never into a CI log or a pipe.
    if std::io::IsTerminal::is_terminal(&std::io::stderr()) {
        eprintln!("tidemark: reading {} …", args.root.display());
    }
    let (code, body) = judged(args)?;
    if let Some(body) = body {
        emit(args, &body)?;
    }
    Ok(code)
}

/// The report in the format asked for.
fn render(format: Format, view: &View) -> String {
    match format {
        Format::Text => report::text(view),
        Format::Json => report::json(view),
        Format::Sarif => report::sarif(view),
        Format::Markdown => report::markdown(view),
    }
}

/// The exit code and the report — none for `baseline`, which says itself what
/// it wrote. Apart from `gate` so the agent hooks can send it elsewhere.
fn judged(args: &Args) -> Result<(u8, Option<String>), Error> {
    if args.base.is_some() || args.changed || args.since.is_some() {
        return base::judged(args);
    }
    let config = load_config(&args.root)?;
    let options = RunOptions {
        only: args.only.clone(),
        imports: args.imports.clone(),
        coverage: args.coverage,
        ages: ages::ages_for(&args.root, &config, args.only.as_deref(), false),
        history: drift::history_for(&args.root, &config, args.only.as_deref()),
        within: repository_files(&args.root)?,
        now: ages::now(&args.root),
        ..RunOptions::default()
    };
    let mut run = run_with(&args.root, config, Tree::Disk, &options)?;
    let path = baseline_path(&args.root);
    let was = read_baseline(&path)?;
    let shrunk = compare(&mut run.findings, was.as_ref(), Some(&run.ran));
    if args.command == Command::Baseline {
        return write_mark(args, &path, run, was).map(|code| (code, None));
    }
    let fell = compare_floors(&run.floors, was.as_ref(), Some(&run.ran));
    let fresh = run.findings.iter().chain(&fell).any(Finding::is_new);
    let renamed = renames::hint(&args.root, &run, was.as_ref(), fresh, None);
    let gating = args.command == Command::Check;
    // A count that fell is not a finding in a file; it is shown, and gates, like one.
    let mut findings: Vec<Finding> = std::mem::take(&mut run.findings);
    findings.extend(fell);
    let origin = origin::origin_of(&args.root);
    let view = View {
        root: &origin.root,
        commit: origin.commit.as_deref(),
        version: VERSION,
        files: run.files,
        findings: &findings,
        ran: &run.ran,
        waived: &run.waived,
        shrunk: &shrunk,
        gating,
        strict: args.strict || run.config.strict,
        mark: Mark::Baseline,
        changed: None,
        hotspots: None,
        hotspots_window: None,
        coupling: None,
        follows: None,
        records: None,
        health: run.health.as_ref(),
        coverage: run.coverage.as_ref(),
        inventory: Some(&run.sources),
        report_only: &run.report_only,
        renamed: renamed.as_ref(),
    };
    let body = render(args.format, &view);
    Ok((u8::from(view.failed()), Some(body)))
}

/// What a full run reads in a git repository (#123): the files git tracks or
/// would, so a checkout reads what CI's clone holds, not an ignored build
/// output or an agent's scratch. Outside one, every file the walk finds.
pub(crate) fn repository_files(root: &Path) -> Result<Option<BTreeSet<String>>, Error> {
    git::repository_files(root).map_err(|e| Error::Config(e.0))
}

/// `baseline`: move the debt of renamed files with them (#176), lower the mark
/// to what is left; raise it only with `--accept-new`.
fn write_mark(args: &Args, path: &Path, mut run: RunResult, was: Option<Baseline>) -> Result<u8, Error> {
    // Before renames are followed: two entries that become one may list measures.
    let listed = args.measures || was.as_ref().is_some_and(Baseline::lists_measures);
    let (was, carried) = match was {
        Some(was) => {
            let (was, carried) = renames::moved(&args.root, &run, was);
            (Some(was), carried)
        }
        None => (None, Vec::new()),
    };
    let was = was.as_ref();
    compare(&mut run.findings, was, Some(&run.ran));
    let fell = compare_floors(&run.floors, was, Some(&run.ran)).len();
    let ran = Some(run.ran.as_slice());
    let next = Baseline {
        entries: next_entries(&run.findings, was, args.accept_new, ran),
        floors: next_floors(&run.floors, was, args.accept_new, ran),
    };
    let (next, unlisted) = if listed { (next, 0) } else { next.without_measures() };
    write_baseline(path, &next)?;
    let mut out: String = carried.iter().map(moved_line).collect();
    if fell > 0 && !args.accept_new {
        out.push_str(&format!(
            "tidemark: {fell} count{} fell below {} floor and {} NOT lowered (use --accept-new)\n",
            plural(fell),
            if fell == 1 { "its" } else { "their" },
            if fell == 1 { "was" } else { "were" }
        ));
    }
    let fresh = run.findings.iter().filter(|f| f.is_new()).count();
    let after = next.entries.len();
    match was {
        Some(b) => {
            out.push_str(&format!(
                "tidemark: baseline {} -> {after} entr{}",
                b.entries.len(),
                if after == 1 { "y" } else { "ies" }
            ));
            if fresh > 0 && !args.accept_new {
                out.push_str(&format!("; {fresh} new finding{} NOT recorded (use --accept-new)", plural(fresh)));
            }
            out.push('\n');
        }
        None => out.push_str(&format!(
            "tidemark: baseline created with {after} entr{}\n",
            if after == 1 { "y" } else { "ies" }
        )),
    }
    if unlisted > 0 {
        out.push_str(&unlisted_line(unlisted));
    }
    print(&out)
}

/// What the file does not say, and how to have it said.
fn unlisted_line(n: usize) -> String {
    format!(
        "tidemark: {n} entr{} several functions only to the largest of them. Once every CI pin and install is newer \
         than v0.10.0, `tidemark baseline --measures` holds each to its own size (docs/adopting.md, Moving to a new version)\n",
        if n == 1 { "y holds" } else { "ies hold" }
    )
}

/// What moved with one renamed file.
fn moved_line(c: &Carried) -> String {
    let entries = format!("{} entr{}", c.entries, if c.entries == 1 { "y" } else { "ies" });
    let floors = if c.floors == 0 { String::new() } else { format!(", {} floor{}", c.floors, plural(c.floors)) };
    format!("tidemark: renamed {} -> {}: its mark moved with it ({entries}{floors})\n", c.from, c.to)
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
