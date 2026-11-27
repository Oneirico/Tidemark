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
//! `tidemark init --agent-hooks` writes these into `.claude/settings.json`.
use std::io::{IsTerminal, Read};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use super::{error_text, judged, parse_args};

mod settings;
mod write;

pub(super) use settings::{RUNNER, write_agent_hooks};

/// What Claude Code says on stdin that the hook reads.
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

/// One run, its report on stderr (what Claude Code hands the agent); the hook's code.
fn run_one(mut argv: Vec<String>, root: &Path, cwd: &Path) -> u8 {
    argv.push("--root".to_owned());
    argv.push(root.display().to_string());
    let args = match parse_args(&argv, cwd) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("tidemark: {e}");
            return 1;
        }
    };
    match judged(&args) {
        Ok((code, body)) => {
            eprint!("{}", body.unwrap_or_default());
            to_hook(code)
        }
        Err(e) => {
            eprintln!("{}", error_text(&e));
            1
        }
    }
}

fn var(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

pub(super) fn main(argv: &[String], cwd: &Path) -> ExitCode {
    let kind = argv.first().map(String::as_str);
    let Some(kind @ ("edit" | "stop" | "write")) = kind else {
        eprintln!("tidemark hook: say edit, stop or write");
        return ExitCode::from(1);
    };
    let text = stdin_text();
    let input = parse_input(&text);
    let root = var("CLAUDE_PROJECT_DIR").or(input.cwd).map_or_else(|| cwd.to_path_buf(), PathBuf::from);
    if kind == "write" {
        let value = serde_json::from_str(&text).unwrap_or_default();
        let Some(path) = write::file_path(&value) else { return ExitCode::from(0) };
        let verdict = write::judge(&root, &path);
        eprint!("{}", if verdict.err.is_empty() { String::new() } else { verdict.err + "\n" });
        return ExitCode::from(verdict.code);
    }
    let base = var("TIDEMARK_BASE");
    let worst = plan(kind, base.as_deref()).into_iter().map(|run| run_one(run, &root, cwd)).max().unwrap_or(0);
    if worst == 2 && kind == "stop" && input.stop_hook_active {
        eprintln!("tidemark: still above the mark after one more try — left for the person to decide");
        return ExitCode::from(0);
    }
    ExitCode::from(worst)
}

#[cfg(test)]
mod tests;
