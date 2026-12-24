//! `tidemark overview` (#73): rounds of a repository side by side. Each
//! round's tree is read from git's objects and run in memory by today's
//! config, as `--base` reads an old tree, so every round is measured by the
//! same rules. Report only — it never exits 1.
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use super::base::scratch::Scratch;
use super::help::unknown_option;
use crate::engine::Error;
use crate::engine::baseline::{Baseline, read_baseline};
use crate::engine::config::{Config, load_config};
use crate::engine::overview::{RoundRun, overview};
use crate::engine::run::{RunOptions, RunResult, Tree, run_with};
use crate::git;
use crate::report::{overview_html, overview_json, overview_text};

#[cfg(test)]
mod tests;

const USAGE: &str = "\
tidemark overview --rounds <name>=<ref>,<name>=<ref>[,…] [--format text|json|html]
                  [--top N] [--root <dir>] [--output <file>]

  Measures each round's tree — read from git's objects, run by today's
  .tidemark/config.json — and sets the rounds side by side: totals, findings
  per rule and per top-level directory, functions per complexity and
  parameter band, the N most complex and widest functions and the classes
  with the most methods (--top, default 10), and the files whose code lines
  or health moved most from the first round to the last. `--format json`
  writes tidemark/overview@1 (docs/overview.md); `--format html` one
  self-contained page drawn from it, for a CI artifact. Report only.

Exit: 0 the overview was written · 2 usage, config or git error. Never 1.
";

const DEFAULT_TOP: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Format {
    Text,
    Json,
    /// One self-contained page (#74), drawn from the JSON's value.
    Html,
}

/// Every option `parse` takes, for the nearest to a mistyped one.
const OPTIONS: &[&str] = &["--root", "--rounds", "--output", "--format", "--top", "--help"];

#[derive(Debug, PartialEq)]
pub(super) struct Args {
    root: PathBuf,
    /// (name, ref), in the order given.
    rounds: Vec<(String, String)>,
    format: Format,
    top: usize,
    output: Option<PathBuf>,
    help: bool,
}

/// `initial=v1.0,round1=abc123`: at least two, every name once.
pub(super) fn parse_rounds(v: &str) -> Result<Vec<(String, String)>, String> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for item in v.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let Some((name, reference)) = item.split_once('=').map(|(n, r)| (n.trim(), r.trim())) else {
            return Err(format!("--rounds: \"{item}\" is not <name>=<ref>"));
        };
        if name.is_empty() || reference.is_empty() {
            return Err(format!("--rounds: \"{item}\" is not <name>=<ref>"));
        }
        if !seen.insert(name.to_owned()) {
            return Err(format!("--rounds: the round name \"{name}\" is given twice"));
        }
        out.push((name.to_owned(), reference.to_owned()));
    }
    if out.len() < 2 {
        return Err("--rounds needs at least two rounds, <name>=<ref>,<name>=<ref>: an overview compares".to_owned());
    }
    Ok(out)
}

pub(super) fn parse(argv: &[String], cwd: &Path) -> Result<Args, String> {
    let mut a = Args {
        root: cwd.to_path_buf(),
        rounds: Vec::new(),
        format: Format::Text,
        top: DEFAULT_TOP,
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
            "--rounds" => a.rounds = parse_rounds(&value()?)?,
            "--output" => a.output = Some(cwd.join(value()?)),
            "--format" => {
                a.format = match value()?.as_str() {
                    "json" => Format::Json,
                    "text" => Format::Text,
                    "html" => Format::Html,
                    _ => return Err("overview: --format must be text, json or html".to_owned()),
                }
            }
            "--top" => {
                a.top = value()?.parse().ok().filter(|n| *n > 0).ok_or("--top must be a whole number above 0")?;
            }
            "--help" | "-h" => {
                a.help = true;
                return Ok(a);
            }
            other => return Err(unknown_option(other, OPTIONS, "tidemark overview --help")),
        }
    }
    if a.rounds.is_empty() && !a.help {
        return Err("overview needs --rounds <name>=<ref>,<name>=<ref>".to_owned());
    }
    Ok(a)
}

pub(super) fn main(argv: &[String], cwd: &Path) -> ExitCode {
    super::own_command(
        parse(argv, cwd),
        USAGE,
        |a| a.help,
        |a| run(a).and_then(|body| super::write_out(a.output.as_deref(), &body)),
    )
}

fn git_error(e: git::GitError) -> Error {
    Error::Config(e.0)
}

/// One commit's tree, run in memory by `config`, as `--base` runs it, and
/// the baseline it commits. A baseline this Tidemark cannot read (an older
/// version) is none: the overview reports, it does not refuse a past round.
fn run_at(root: &Path, commit: &str, config: &Config) -> Result<(RunResult, Option<Baseline>), Error> {
    let blobs = git::read_tree(root, commit).map_err(git_error)?;
    let scratch = Scratch::new()?;
    scratch.write_others(&blobs)?;
    let run = run_with(scratch.path(), config.clone(), Tree::Memory(&blobs), &RunOptions::default())?;
    Ok((run, read_baseline(&super::baseline_path(scratch.path())).ok().flatten()))
}

/// The overview, rendered; every ref is resolved before any tree is run.
pub(super) fn run(args: &Args) -> Result<String, Error> {
    git::prefix_of(&args.root).map_err(git_error)?;
    let commits = args
        .rounds
        .iter()
        .map(|(name, reference)| {
            git::resolve_commit(&args.root, reference)
                .map_err(|e| Error::Config(format!("--rounds: round \"{name}\": {}", e.0)))
        })
        .collect::<Result<Vec<String>, Error>>()?;
    let config = load_config(&args.root)?;
    let runs = commits.iter().map(|c| run_at(&args.root, c, &config)).collect::<Result<Vec<_>, Error>>()?;
    let rounds: Vec<RoundRun> = args
        .rounds
        .iter()
        .zip(&commits)
        .zip(&runs)
        .map(|(((name, reference), commit), (run, baseline))| RoundRun {
            name,
            reference,
            commit,
            run,
            baseline: baseline.as_ref(),
        })
        .collect();
    let o = overview(&rounds, super::VERSION, args.top);
    Ok(match args.format {
        Format::Text => overview_text(&o),
        Format::Json => overview_json(&o),
        Format::Html => overview_html(&o),
    })
}
