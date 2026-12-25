//! `tidemark mutate` (#42): its arguments, its ratchet and its report. The
//! work is in `crate::mutate`.
//!
//! Each test file's command comes from `.tidemark/config.json` →
//! `mutate.commands`. Survivors are findings of `mutation/survived`,
//! ratcheted against `.tidemark/baseline.json`:
//!
//!   (default)     exit 1 when a mutant survives that the baseline does not hold
//!   --record      lower the mark to what survived now (shrink-only), for the
//!                 mutants this run executed; `--accept-new` also records new
//!                 survivors, in a diff a reviewer reads
//!   --plan        list the mutants and run nothing
//!
//! The sample is biased: mutants sit where a test already reads source text,
//! so the survival rate describes the flagged tests, not the suite.
//!
//! Exit: 0 no new survivor · 1 a new survivor · 2 usage, config, or a file that would not restore.
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde::Serialize;

use super::help::unknown_option;
use crate::checks::finding::{BaselineState, Finding};
use crate::engine::Error;
use crate::engine::baseline::{Baseline, compare, next_entries, read_baseline, write_baseline};
use crate::mutate::{self, DEFAULT_MAX, Done, Ran, Skipped, Summary, survivor_finding};

mod report;
#[cfg(test)]
mod tests;

const USAGE: &str = "\
tidemark mutate [--root <dir>] [--tests <glob,glob>] [--max <n>]
                [--plan] [--record [--accept-new]] [--format text|json] [--output <file>]

  Plants a bug under each test that pins source text (`source-pins`), runs
  that test file alone with its command from .tidemark/config.json →
  mutate.commands, in a throwaway copy, and ratchets the survivors
  (`mutation/survived`) against .tidemark/baseline.json.

  --plan        list the mutants; run nothing
  --record      lower the mark to what survived (shrink-only); with
                --accept-new, record new survivors too
  --tests       only test files matching these globs
  --max         mutants per run, at most (default: mutate.max, else 100)

Exit: 0 no new survivor · 1 a new survivor · 2 usage, config, or a file that would not restore.
";

/// Every option `parse` takes, for the nearest to a mistyped one.
const OPTIONS: &[&str] =
    &["--root", "--tests", "--max", "--plan", "--record", "--accept-new", "--format", "--output", "--help"];

#[derive(Debug, PartialEq)]
pub(super) struct Args {
    root: PathBuf,
    tests: Option<Vec<String>>,
    max: Option<usize>,
    plan: bool,
    record: bool,
    accept_new: bool,
    json: bool,
    output: Option<PathBuf>,
    help: bool,
}

pub(super) fn parse(argv: &[String], cwd: &Path) -> Result<Args, String> {
    let mut a = Args {
        root: cwd.to_path_buf(),
        tests: None,
        max: None,
        plan: false,
        record: false,
        accept_new: false,
        json: false,
        output: None,
        help: false,
    };
    let mut rest = argv.iter();
    while let Some(flag) = rest.next() {
        let mut value = || match rest.next() {
            Some(v) if !v.starts_with("--") => Ok(v.clone()),
            _ => Err(format!("{flag} needs a value")),
        };
        match flag.as_str() {
            "--root" => a.root = cwd.join(value()?),
            "--tests" => a.tests = Some(value()?.split(',').map(str::to_owned).collect()),
            "--max" => match value()?.parse::<usize>() {
                Ok(n) if n > 0 => a.max = Some(n),
                _ => return Err("--max must be a positive integer".to_owned()),
            },
            "--plan" => a.plan = true,
            "--record" => a.record = true,
            "--accept-new" => a.accept_new = true,
            "--format" => match value()?.as_str() {
                "text" => a.json = false,
                "json" => a.json = true,
                _ => return Err("--format must be text or json".to_owned()),
            },
            "--output" => a.output = Some(cwd.join(value()?)),
            "--help" | "-h" => {
                a.help = true;
                return Ok(a);
            }
            other => return Err(unknown_option(other, OPTIONS, "tidemark mutate --help")),
        }
    }
    Ok(a)
}

pub(super) fn main(argv: &[String], cwd: &Path) -> ExitCode {
    let args = match parse(argv, cwd) {
        Ok(a) => a,
        Err(e) => return fail(&e),
    };
    if args.help {
        return super::said(USAGE);
    }
    match run(&args) {
        Ok(code) => ExitCode::from(code),
        Err(message) => {
            eprintln!("{message}");
            ExitCode::from(2)
        }
    }
}

fn fail(message: &str) -> ExitCode {
    eprintln!("tidemark: {message}");
    ExitCode::from(2)
}

fn emit(args: &Args, body: &str) -> Result<(), Error> {
    super::write_out(args.output.as_deref(), body)
}

/// The run; an error is the line to print.
fn run(args: &Args) -> Result<u8, String> {
    let engine = |e: Error| super::error_text(&e);
    let path = super::baseline_path(&args.root);
    let was = read_baseline(&path).map_err(engine)?;
    let mut plan = mutate::plan(&args.root, args.tests.as_deref()).map_err(engine)?;
    let max = args.max.or(plan.settings.max).unwrap_or(DEFAULT_MAX);
    plan.mutants.truncate(max);
    if args.plan {
        let body = if args.json { to_json(&plan.mutants) } else { report::plan_text(&plan) };
        emit(args, &body).map_err(engine)?;
        return Ok(0);
    }
    let mut log = |line: &str| eprintln!("{line}");
    let mut options = mutate::Options { log: &mut log, ci_set: std::env::var_os("CI").is_some() };
    let mut ran =
        mutate::execute(&args.root, &plan, &mut options).map_err(|e| format!("tidemark: mutate stopped: {e}"))?;
    let mut findings: Vec<Finding> = ran
        .mutants
        .iter()
        .filter(|m| m.result == mutate::Fate::Survived)
        .map(|m| survivor_finding(&m.mutant))
        .collect();
    let ran_checks = ["mutation".to_owned()];
    compare(&mut findings, was.as_ref(), Some(&ran_checks));
    mark(&mut ran, &findings);
    if args.record {
        let executed: BTreeSet<String> =
            ran.mutants.iter().map(|m| survivor_finding(&m.mutant).baseline_key()).collect();
        write_baseline(&path, &recorded(was.as_ref(), &findings, &executed, args.accept_new)).map_err(engine)?;
    }
    let fresh = if args.record && args.accept_new { 0 } else { findings.iter().filter(|f| f.is_new()).count() };
    let report = Report {
        tool: "tidemark",
        command: "mutate",
        root: args.root.display().to_string(),
        planned: plan.planned,
        summary: mutate::summary(&ran),
        mutants: &ran.mutants,
        skipped: &ran.skipped,
        fresh,
    };
    let body = if args.json { to_json(&report) } else { report::text(&report) };
    emit(args, &body).map_err(engine)?;
    Ok(u8::from(fresh > 0))
}

/// Each survivor's baseline state, from its finding.
fn mark(ran: &mut Ran, findings: &[Finding]) {
    let mut states = findings.iter().map(|f| f.baseline);
    for m in ran.mutants.iter_mut().filter(|m| m.result == mutate::Fate::Survived) {
        m.baseline = states.next().flatten();
    }
}

/// The baseline to write: mutation entries for executed mutants follow this
/// run; those of mutants it did not run (`--tests`, `--max`) stay, as does
/// every other check's entry and every floor.
pub(super) fn recorded(
    was: Option<&Baseline>,
    findings: &[Finding],
    executed: &BTreeSet<String>,
    accept_new: bool,
) -> Baseline {
    let ran_checks = ["mutation".to_owned()];
    let mut entries = next_entries(findings, was, accept_new, Some(&ran_checks));
    for (k, e) in was.into_iter().flat_map(|b| &b.entries) {
        if k.starts_with("mutation|") && !executed.contains(k) {
            entries.entry(k.clone()).or_insert_with(|| e.clone());
        }
    }
    Baseline { entries, floors: was.map(|b| b.floors.clone()).unwrap_or_default() }
}

#[derive(Serialize)]
struct Report<'a> {
    tool: &'static str,
    command: &'static str,
    root: String,
    planned: usize,
    mutants: &'a [Done],
    skipped: &'a [Skipped],
    summary: Summary,
    fresh: usize,
}

// Plain structs of strings and numbers: serializing them cannot fail.
fn to_json<T: Serialize>(value: &T) -> String {
    serde_json::to_string_pretty(value).unwrap_or_default() + "\n"
}

/// Whether a survivor is news.
fn is_new(m: &Done) -> bool {
    m.baseline == Some(BaselineState::New)
}
