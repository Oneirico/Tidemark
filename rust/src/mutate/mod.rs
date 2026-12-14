//! `tidemark mutate` (#42, ADR-0002): plant a bug under each pinned test, run
//! that test file alone, and record whether it noticed — the evidence the
//! static `source-pins` check can only point at (ADR-0002 §2.2).
//!
//! With `git`, the only code that runs a process. It runs the repository's
//! OWN test command, as declared in `.tidemark/config.json` (`mutate.commands`),
//! with no shell, in a throwaway copy (`isolate`), each run in a process group
//! of its own (`process`, ADR-0003 §2.1). It never reaches the network.
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::LazyLock;
use std::time::Duration;

use regex::Regex;
use serde::Serialize;

use crate::checks::context::SourceFile;
use crate::checks::finding::{BaselineState, Finding, Severity};
use crate::checks::glob::matches_any;
use crate::checks::source_pins::{pins_in, resolve};
use crate::engine::Error;
use crate::engine::config::{Config, MutateCommand, MutateSettings, load_config};
use crate::engine::files;

pub mod isolate;
pub mod operators;
pub mod process;
#[cfg(test)]
mod tests;

const DEFAULT_TIMEOUT_S: f64 = 300.0;
pub const DEFAULT_MAX: usize = 100;
const LINES_PER_PIN: usize = 2;

/// One planned bug.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Mutant {
    pub test: String,
    pub target: String,
    /// 1-based.
    pub line: usize,
    pub op: String,
    pub original: String,
    pub text: String,
}

/// What became of one mutant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Fate {
    Killed,
    Survived,
    /// The language refused to load it; no test caught a bug, and it is not counted.
    Invalid,
}

#[derive(Clone, Debug, Serialize)]
pub struct Done {
    #[serde(flatten)]
    pub mutant: Mutant,
    pub result: Fate,
    pub ms: u64,
    /// The output's end, when the test did not fail.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tail: Option<String>,
    /// For a survivor: whether the baseline holds it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub baseline: Option<BaselineState>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Skipped {
    pub test: String,
    pub reason: String,
}

pub struct Plan {
    pub config: Config,
    pub settings: MutateSettings,
    pub mutants: Vec<Mutant>,
    /// Before any `max`.
    pub planned: usize,
}

/// Every mutant the pins name, in a stable order: test files by path, pins in
/// the order the file asserts them. `only`: test files matching these globs.
pub fn plan(root: &Path, only: Option<&[String]>) -> Result<Plan, Error> {
    let config = load_config(root)?;
    let settings = crate::engine::config::mutate_settings(&config.mutate)?;
    let all = files::collect(root, &config)?.files;
    let by_rel: HashMap<&str, &SourceFile> = all.iter().map(|f| (f.rel.as_str(), f)).collect();
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for file in all.iter().filter(|f| f.is_test && only.is_none_or(|g| matches_any(&f.rel, g))) {
        let assertions = assertions_by_line(file);
        for pin in pins_in(file, &by_rel) {
            let Some(target) = resolve(&pin.literal, &file.rel, &by_rel).and_then(|t| by_rel.get(t)) else { continue };
            if target.is_test {
                continue;
            }
            let row = usize::try_from(pin.line).unwrap_or(usize::MAX).saturating_sub(1);
            let assertion = assertions.get(&row).cloned().or_else(|| file.raw.get(row).cloned()).unwrap_or_default();
            let lines = operators::pinned_lines(&target.raw, &assertion, &pin.literal);
            for i in lines.into_iter().take(LINES_PER_PIN) {
                out.extend(mutants_on(file, target, i).into_iter().filter(|m| seen.insert(identity(m))));
            }
        }
    }
    let planned = out.len();
    Ok(Plan { config, settings, mutants: out, planned })
}

/// The mutants of one line of `target`, under one test file.
fn mutants_on(test: &SourceFile, target: &SourceFile, i: usize) -> Vec<Mutant> {
    let original = target.raw.get(i).cloned().unwrap_or_default();
    operators::mutants_of(target, i)
        .into_iter()
        .map(|m| Mutant {
            test: test.rel.clone(),
            target: target.rel.clone(),
            line: i.saturating_add(1),
            op: m.op,
            original: original.clone(),
            text: m.text,
        })
        .collect()
}

/// Two pins on one line plant its bugs once.
fn identity(m: &Mutant) -> (String, String, usize, String) {
    (m.test.clone(), m.target.clone(), m.line, m.op.clone())
}

/// The text of each whole assertion, by the 0-based line it starts on: what a
/// pin claims to guard is read from the assertion, not only from its first line.
fn assertions_by_line(file: &SourceFile) -> HashMap<usize, String> {
    let mut out: HashMap<usize, String> = HashMap::new();
    let Some(reads) = file.pack.caps.gates.and_then(|g| g.reads) else { return out };
    let Some(tree) = file.parsed().tree.as_ref() else { return out };
    let mut inside = 0;
    for node in crate::lang::gates::descendants(tree.root_node()) {
        // The outermost assertion only: `expect(a)` inside `expect(a).toBe(b)` is the same one.
        if node.start_byte() < inside || !(reads.assertion)(node, &file.text) {
            continue;
        }
        inside = node.end_byte();
        let text = crate::lang::text_of(&node, &file.text);
        let entry = out.entry(node.start_position().row).or_default();
        if !entry.is_empty() {
            entry.push('\n');
        }
        entry.push_str(text);
    }
    out
}

/// The command that runs one test file: argv, cwd (repository-relative), timeout.
pub fn command_for(test: &str, commands: &[MutateCommand]) -> Option<(Vec<String>, String, Duration)> {
    let c = commands.iter().find(|c| matches_any(test, &c.tests))?;
    let cwd = c.cwd.as_deref().unwrap_or(".").trim_start_matches("./").trim_end_matches('/');
    let cwd = if cwd.is_empty() { "." } else { cwd };
    let file = relative(cwd, test);
    let argv = c.run.iter().map(|a| a.replace("{file}", &file)).collect();
    let timeout = Duration::try_from_secs_f64(c.timeout.unwrap_or(DEFAULT_TIMEOUT_S)).unwrap_or(Duration::MAX);
    Some((argv, cwd.to_owned(), timeout))
}

/// `path` as seen from directory `from`, both repository-relative.
fn relative(from: &str, path: &str) -> String {
    if from == "." {
        return path.to_owned();
    }
    let (a, b): (Vec<&str>, Vec<&str>) = (from.split('/').collect(), path.split('/').collect());
    let common = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let up = a.len().saturating_sub(common);
    let parts: Vec<&str> = std::iter::repeat_n("..", up).chain(b.into_iter().skip(common)).collect();
    if parts.is_empty() { path.to_owned() } else { parts.join("/") }
}

// A mutant the language refuses to load was not caught by a test; it is not
// counted. Rust's `error[E…]` and Go's `[build failed]` are a mutant the
// compiler refused.
static INVALID: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"SyntaxError|IndentationError|TabError|ParseError|Unexpected token|ERROR: LoadError: syntax|error\[E\d{4}\]|\[build failed\]",
    )
    .ok()
});

pub struct Ran {
    pub mutants: Vec<Done>,
    pub skipped: Vec<Skipped>,
}

/// How a run talks to its caller: progress lines, and whether the
/// environment already says `CI` (the CLI reads it).
pub struct Options<'a> {
    pub log: &'a mut dyn FnMut(&str),
    pub ci_set: bool,
}

/// Run the plan. Each test file runs once unmutated first; one that does not
/// pass is skipped, not counted. A file that does not restore stops the run.
pub fn execute(root: &Path, plan: &Plan, options: &mut Options) -> Result<Ran, Error> {
    let mut copy = isolate::isolate(root, &plan.settings.link)?;
    let set_ci = !options.ci_set;
    let mut green: HashMap<String, Option<String>> = HashMap::new();
    let (mut done, mut skipped) = (Vec::new(), Vec::new());
    for m in &plan.mutants {
        let cmd = command_for(&m.test, &plan.settings.commands);
        if !green.contains_key(&m.test) {
            let reason = match &cmd {
                None => Some("no command in mutate.commands matches it".to_owned()),
                Some((argv, cwd, timeout)) => unmutated(&process::run(argv, &copy.dir.join(cwd), *timeout, set_ci)),
            };
            if let Some(r) = &reason {
                skipped.push(Skipped { test: m.test.clone(), reason: r.clone() });
                (options.log)(&format!("skip {}: {r}", m.test));
            }
            green.insert(m.test.clone(), reason);
        }
        let (Some((argv, cwd, timeout)), Some(None)) = (&cmd, green.get(&m.test)) else { continue };
        let target = copy.dir.join(&m.target);
        let text = std::fs::read_to_string(&target).map_err(|e| Error::Io(format!("{}: {e}", m.target)))?;
        let mut lines: Vec<&str> = text.split('\n').collect();
        if let Some(l) = lines.get_mut(m.line.saturating_sub(1)) {
            *l = &m.text;
        }
        copy.plant(&m.target, &lines.join("\n"))?;
        let outcome = process::run(argv, &copy.dir.join(cwd), *timeout, set_ci);
        copy.restore(&m.target)?;
        let result = fate(&outcome);
        let tail = (result != Fate::Killed).then(|| tail(&outcome.output));
        (options.log)(&format!("{:<8} {:<10} {}:{}  ({})", name(result), m.op, m.target, m.line, m.test));
        done.push(Done { mutant: m.clone(), result, ms: outcome.ms, tail, baseline: None });
    }
    Ok(Ran { mutants: done, skipped })
}

/// Why an unmutated run does not count as green, or `None` when it passed.
fn unmutated(o: &process::Outcome) -> Option<String> {
    let why = match o.exit {
        process::Exit::Pass => return None,
        process::Exit::Fail => "fail",
        process::Exit::Timeout => "timeout",
        process::Exit::Error => "error",
    };
    Some(match &o.error {
        Some(e) => format!("fails unmutated ({why}: {e})"),
        None => format!("fails unmutated ({why})"),
    })
}

fn fate(o: &process::Outcome) -> Fate {
    match o.exit {
        process::Exit::Pass => Fate::Survived,
        process::Exit::Fail if INVALID.as_ref().is_some_and(|re| re.is_match(&o.output)) => Fate::Invalid,
        _ => Fate::Killed,
    }
}

pub fn name(f: Fate) -> &'static str {
    match f {
        Fate::Killed => "killed",
        Fate::Survived => "survived",
        Fate::Invalid => "invalid",
    }
}

fn tail(output: &str) -> String {
    let n = output.chars().count();
    output.chars().skip(n.saturating_sub(400)).collect()
}

/// A survivor's finding, ratcheted like any other: keyed by target, operator
/// and the line as written — never its number.
pub fn survivor_finding(m: &Mutant) -> Finding {
    let key = format!("{} {} {}", m.target, m.op, m.original.trim());
    let planted: String = m.text.trim().chars().take(80).collect();
    let message = format!("a bug planted in {}:{} ({}: `{planted}`) left this test green", m.target, m.line, m.op);
    Finding::new("mutation", "survived", Severity::Medium, &m.test, 0, &key, &message)
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub killed: usize,
    pub survived: usize,
    pub invalid: usize,
    pub skipped_tests: usize,
    pub survival_rate: f64,
}

pub fn summary(ran: &Ran) -> Summary {
    let n = |f: Fate| ran.mutants.iter().filter(|m| m.result == f).count();
    let (killed, survived) = (n(Fate::Killed), n(Fate::Survived));
    let judged = killed.saturating_add(survived);
    let rate = if judged == 0 { 0.0 } else { (survived as f64 / judged as f64 * 1000.0).round() / 1000.0 };
    Summary { killed, survived, invalid: n(Fate::Invalid), skipped_tests: ran.skipped.len(), survival_rate: rate }
}
