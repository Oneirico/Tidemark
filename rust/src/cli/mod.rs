//! The shell: arguments, commands, exit codes.
//! Exit: 0 clean · 1 findings above the mark (or, strict, a mark not
//! lowered) · 2 usage or config error.
use std::collections::BTreeSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::checks::finding::Finding;
use crate::engine::Error;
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
mod hook;
mod impact;
mod init;
mod mcp;
mod merge;
mod mutate;
mod overview;
mod schema;
mod since;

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
  schema     Print the JSON Schema of .tidemark/config.json.
  languages  Print which languages each check reads, from what it needs
             and what each language's pack offers (docs/checks.md, #89).
  init       Write a starter .tidemark/config.json and the first baseline.
             `--own-domain a.com,b.com` names the organisation's domains;
             `--force` overwrites an existing config; `--agent-hooks` writes
             Claude Code's hooks into .claude/settings.json, or with
             `--agent gemini,codex,copilot` those agents' (#44).
  mutate     Plant a bug under each test that pins source text, run that
             test file alone, ratchet the survivors (#42): `tidemark mutate
             --help`. Runs the repository's own test commands.
  impact     The change map of one change (#54): `tidemark impact --base
             <commit>` writes tidemark/impact@1 JSON — the test files that
             reach each changed file through imports, the changed source no
             test reaches, and where the graph is blind. Report only.
  overview   Rounds side by side (#73): `tidemark overview --rounds
             initial=<ref>,round1=<ref>` measures each commit's tree by
             today's config — totals, findings per rule and directory,
             complexity and parameter bands, the most complex functions,
             the files that moved most. `--format json` writes
             tidemark/overview@1. Report only: `tidemark overview --help`.
  hook       `hook edit` / `hook stop` / `hook write`: Claude Code's hooks
             (#54, #88) — the changed files after an edit, the full check
             before stopping, and a new Markdown file outside
             documents.homes refused before it is written; exit 2 hands
             the findings to the agent. `--agent <name>` answers Gemini
             CLI, Codex or Copilot in their own terms (#44).
  merge-baseline <ancestor> <ours> <theirs>
             git's merge driver for the baseline (#90): merges three
             versions entry by entry, never weaker than either side; two
             moves that cannot both hold are left as conflict markers,
             exit 1. `tidemark merge-baseline --help` says how to wire it.
  mcp        An MCP server on stdin/stdout for any agent (#44): tools
             `check` (these files, or the whole tree) and `explain`.
             `--root <dir>`; no network.

Options: --root <dir> (default: cwd) · --format text|json|sarif|markdown ·
         --output <file> · --only <id,id> · --accept-new ·
         --strict (check): fail while an entry that fell is still recorded
           at its old value — `tidemark baseline` lowers it (#87) ·
         --own-domain <a.com,b.com> · --force (init) · --agent-hooks (init) ·
         --import <tool.sarif> (repeatable): another tool's findings, ratcheted ·
         --coverage: read the test layers' LCOV files (config `coverage`) and
           ratchet code no layer runs, or only end-to-end layers do ·
         --base <commit> (check, report): judge against the mark as it stood
           at that commit — its tree's findings, by today's config — not the
           baseline file; with it, `report` and JSON also list hotspots ·
         --changed (check, report): only the files that differ from HEAD (or
           from --base); short text, for an agent's edit hook ·
         --since 30d|12w|<YYYY-MM-DD> (report): rank the hotspots by commits
           in that window, up to HEAD's commit, instead of since --base, and
           list the files that keep changing together, with or without an
           import between them (#147)

The sweep, which reads every repository a GitHub App can see, is a script
around this binary, not part of it (ADR-0003 §2.3).

Exit: 0 clean · 1 findings above the mark (or, strict, a mark not
lowered) · 2 usage or config error.
";

pub fn main(argv: &[String]) -> ExitCode {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    // Commands with arguments of their own.
    match argv.first().map(String::as_str) {
        Some("mutate") => return mutate::main(argv.get(1..).unwrap_or_default(), &cwd),
        Some("hook") => return hook::main(argv.get(1..).unwrap_or_default(), &cwd),
        Some("impact") => return impact::main(argv.get(1..).unwrap_or_default(), &cwd),
        Some("mcp") => return mcp::main(argv.get(1..).unwrap_or_default(), &cwd),
        Some("merge-baseline") => return merge::main(argv.get(1..).unwrap_or_default()),
        Some("overview") => return overview::main(argv.get(1..).unwrap_or_default(), &cwd),
        _ => {}
    }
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
        Command::Schema => print(&schema::text()),
        Command::Languages => print(&crate::engine::languages::table()),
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
        print!("{usage}");
        return ExitCode::SUCCESS;
    }
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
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
    let fell = compare_floors(&run.floors, was.as_ref(), Some(&run.ran));
    if args.command == Command::Baseline {
        return write_mark(args, &path, &run, was.as_ref(), fell.len()).map(|code| (code, None));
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
