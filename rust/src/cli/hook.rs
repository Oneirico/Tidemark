//! The code-health loop inside an agent (#54): Claude Code runs a hook after
//! each edit and before it stops, and reads stderr when a hook exits 2.
//!
//!   tidemark hook edit   after Edit/Write: `check --changed` — the files the
//!                        agent touched, the per-file checks, a short answer;
//!   tidemark hook stop   before the agent says it is done: the full `check`,
//!                        and `check --base $TIDEMARK_BASE` when that is set
//!                        (the feature's start commit);
//!   tidemark hook write  before Write: a new Markdown file outside
//!                        `documents.homes` is refused (#88, `write.rs`).
//!
//! Exit 2 (Claude Code: "show stderr to the agent") when something is above
//! the mark; 1 (shown to the person, not the agent) when Tidemark itself could
//! not run — a broken config should not trap the agent in a loop. A stop that
//! was already sent back once (`stop_hook_active`) is let through, with the
//! findings left for the person, so an agent that cannot fix one does not spin.
//!
//! `--agent gemini|codex|copilot` answers that agent instead (#44, `agent.rs`):
//! its root, and its way of handing findings back.
//!
//! `tidemark init --agent-hooks [--agent …]` writes these where each agent reads them.
use std::io::{IsTerminal, Read};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use super::help::{asks_help, unknown_option};
use super::nearest::{did_you_mean, nearest};
use super::{error_text, judged, parse_args, said, say};

mod agent;
mod settings;
mod write;

pub(super) use agent::{Agent, NAMES};
pub(super) use settings::{RUNNER, write_agent_hooks};

const USAGE: &str = "\
tidemark hook edit|stop|write [--agent claude|gemini|codex|copilot]

  Run by a coding agent, which describes its own event on stdin.

  edit      after an edit: the files that differ from HEAD, by the checks that
            read one file at a time
  stop      before the agent says it is done: the full check, and the check
            against $TIDEMARK_BASE when that is set
  write     before a file is written: a new Markdown file outside
            documents.homes is refused
  --agent   whose events and answers to speak (default: claude)

`tidemark init --agent-hooks` writes the hooks where each agent reads them.

Exit, for claude: 0 nothing to fix · 2 findings, on stderr, for the agent ·
1 Tidemark could not run, for the person.
";

const KINDS: &[&str] = &["edit", "stop", "write"];

/// What the agent says on stdin that the hook reads: every agent here names
/// these two fields alike.
#[derive(Debug, Default, PartialEq, Eq)]
struct Input {
    stop_hook_active: bool,
    cwd: Option<String>,
}

/// `{ stop_hook_active, cwd, … }`; anything unreadable is no input.
fn parse_input(text: &str) -> Input {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(text) else { return Input::default() };
    Input {
        stop_hook_active: v.get("stop_hook_active").and_then(serde_json::Value::as_bool).unwrap_or(false),
        cwd: v.get("cwd").and_then(serde_json::Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned),
    }
}

/// What Claude Code wrote on stdin; nothing from a terminal or a failed read.
fn stdin_text() -> String {
    let mut stdin = std::io::stdin();
    let mut text = String::new();
    if stdin.is_terminal() || stdin.read_to_string(&mut text).is_err() {
        return String::new();
    }
    text
}

/// Tidemark's exit codes, as Claude Code reads a hook's: findings (1) go to
/// the agent (2); Tidemark not running (2) goes to the person (1).
fn to_hook(code: u8) -> u8 {
    match code {
        0 => 0,
        1 => 2,
        _ => 1,
    }
}

/// The runs a hook makes: their arguments, before `--root`.
fn plan(kind: &str, base: Option<&str>) -> Vec<Vec<String>> {
    let words = |w: &[&str]| w.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    match (kind, base) {
        ("edit", _) => vec![words(&["check", "--changed"])],
        (_, Some(base)) => vec![words(&["check"]), words(&["check", "--base", base])],
        _ => vec![words(&["check"])],
    }
}

/// One run: the hook's code, in Claude Code's terms, and its report.
fn run_one(mut argv: Vec<String>, root: &Path, cwd: &Path) -> (u8, String) {
    argv.push("--root".to_owned());
    argv.push(root.display().to_string());
    let args = match parse_args(&argv, cwd) {
        Ok(a) => a,
        Err(e) => return (1, format!("tidemark: {e}\n")),
    };
    match judged(&args) {
        Ok((code, body)) => (to_hook(code), body.unwrap_or_default()),
        Err(e) => (1, format!("{}\n", error_text(&e))),
    }
}

/// `hook <kind> [--agent <name>]`: the kind and the agent, or why not.
fn parse_hook_args(argv: &[String]) -> Result<(&str, Agent), String> {
    let usage = || format!("tidemark hook: say edit, stop or write, then optionally --agent <{NAMES}>");
    let kind = match argv.first().map(String::as_str) {
        Some(kind @ ("edit" | "stop" | "write")) => kind,
        Some(other) if !nearest(other, KINDS).is_empty() => {
            return Err(usage() + &did_you_mean(&nearest(other, KINDS)));
        }
        _ => return Err(usage()),
    };
    match argv.get(1..).unwrap_or_default() {
        [] => Ok((kind, Agent::Claude)),
        [flag, name] if flag == "--agent" => Agent::named(name)
            .map(|a| (kind, a))
            .ok_or_else(|| format!("tidemark hook: unknown agent \"{name}\" (say {NAMES})")),
        [flag, ..] if flag.starts_with('-') && flag != "--agent" => {
            Err(format!("tidemark: {}", unknown_option(flag, &["--agent", "--help"], "tidemark hook --help")))
        }
        _ => Err(usage()),
    }
}

/// The repository's root: the agent's own variable, else the directory it
/// ran in, or the nearest above it with a `.tidemark/` (an agent may start
/// in a subdirectory), else ours.
fn root_of(agent: Agent, input_cwd: Option<String>, cwd: &Path) -> PathBuf {
    if let Some(dir) = agent.root_var().and_then(var) {
        return PathBuf::from(dir);
    }
    let start = input_cwd.map_or_else(|| cwd.to_path_buf(), PathBuf::from);
    start
        .ancestors()
        .find(|d| d.join(crate::engine::config::CONFIG_DIR).is_dir())
        .map_or(start.clone(), Path::to_path_buf)
}

/// The runs' worst code and their reports, with the second stop let through.
fn verdict(kind: &str, runs: Vec<(u8, String)>, stop_hook_active: bool) -> (u8, String) {
    let worst = runs.iter().map(|r| r.0).max().unwrap_or(0);
    let mut report: String = runs.into_iter().map(|r| r.1).collect();
    if worst == 2 && kind == "stop" && stop_hook_active {
        report.push_str("tidemark: still above the mark after one more try — left for the person to decide\n");
        return (0, report);
    }
    (worst, report)
}

fn var(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

pub(super) fn main(argv: &[String], cwd: &Path) -> ExitCode {
    // Before stdin is read: a person asking for help sends none.
    if asks_help(argv, "--agent") {
        return said(USAGE);
    }
    let (kind, agent) = match parse_hook_args(argv) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(1);
        }
    };
    let text = stdin_text();
    let input = parse_input(&text);
    let root = root_of(agent, input.cwd, cwd);
    if kind == "write" {
        let value = serde_json::from_str(&text).unwrap_or_default();
        let Some(path) = write::file_path(&value) else { return ExitCode::from(0) };
        let verdict = write::judge(&root, &path);
        eprint!("{}", if verdict.err.is_empty() { String::new() } else { verdict.err + "\n" });
        return ExitCode::from(verdict.code);
    }
    let base = var("TIDEMARK_BASE");
    let runs = plan(kind, base.as_deref()).into_iter().map(|run| run_one(run, &root, cwd)).collect();
    let (code, report) = verdict(kind, runs, input.stop_hook_active);
    let reply = agent.answer(kind, code, &report);
    // The exit code is the answer, whether or not anyone still reads.
    if let Err(e) = say(&reply.out) {
        eprintln!("{}", error_text(&e));
    }
    eprint!("{}", reply.err);
    ExitCode::from(reply.code)
}

#[cfg(test)]
mod tests;
