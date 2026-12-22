//! `env`: the environment as an interface. Two rules:
//!
//! - `undeclared`: a variable the code reads that the nearest `.env.example`
//!   never mentions — a knob nobody can find without reading code;
//! - `outside-boundary`: a read outside the files the config names as the
//!   config boundary (`checks.env.boundary`) — configuration entering the
//!   system everywhere instead of in one place. Off until the repository
//!   names its boundary.
//!
//! A read is a node (`process.env.X`, `os.environ["X"]`, `ENV["X"]`, shell's
//! `$X` where the script does not set `X`), so a comment or a string that
//! mentions one is not one.
use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use serde_json::{Map, Value};

use super::context::{Ctx, SourceFile};
use super::fields::list;
use super::finding::{Finding, Scope, Severity};
use super::{Check, Output};
use crate::checks::glob::matches_any;
use crate::lang::{captures, text_of};

pub struct Env;

const ID: &str = "env";

// Read by every process of the platform; never configuration the app declares.
const PLATFORM: &[&str] = &[
    "NODE_ENV",
    "PATH",
    "HOME",
    "PWD",
    "CI",
    "TZ",
    "LANG",
    "USER",
    "SHELL",
    "TMPDIR",
    "HOSTNAME",
    "NEXT_RUNTIME",
    "GITHUB_ACTIONS",
    "PYTHONPATH",
    "JULIA_PROJECT",
    "JULIA_NUM_THREADS",
];
// Set by Windows for every process. Its names are case-insensitive: `SystemRoot`
// and `SYSTEMROOT` are one variable.
const WINDOWS: &[&str] = &[
    "APPDATA",
    "LOCALAPPDATA",
    "PROGRAMDATA",
    "PROGRAMFILES",
    "PROGRAMFILES(X86)",
    "PROGRAMW6432",
    "COMMONPROGRAMFILES",
    "ALLUSERSPROFILE",
    "PUBLIC",
    "SYSTEMROOT",
    "SYSTEMDRIVE",
    "WINDIR",
    "COMSPEC",
    "PATHEXT",
    "USERPROFILE",
    "USERNAME",
    "USERDOMAIN",
    "COMPUTERNAME",
    "HOMEDRIVE",
    "HOMEPATH",
    "TEMP",
    "TMP",
    "OS",
    "PROCESSOR_ARCHITECTURE",
    "NUMBER_OF_PROCESSORS",
];
// Set by GitHub Actions in every job (its documented defaults; never a
// secret: `GITHUB_TOKEN` is passed in by a workflow, so it is not here).
const ACTIONS: &[&str] = &[
    "GITHUB_ACTION",
    "GITHUB_ACTION_PATH",
    "GITHUB_ACTION_REPOSITORY",
    "GITHUB_ACTOR",
    "GITHUB_ACTOR_ID",
    "GITHUB_API_URL",
    "GITHUB_BASE_REF",
    "GITHUB_ENV",
    "GITHUB_EVENT_NAME",
    "GITHUB_EVENT_PATH",
    "GITHUB_GRAPHQL_URL",
    "GITHUB_HEAD_REF",
    "GITHUB_JOB",
    "GITHUB_OUTPUT",
    "GITHUB_PATH",
    "GITHUB_REF",
    "GITHUB_REF_NAME",
    "GITHUB_REF_PROTECTED",
    "GITHUB_REF_TYPE",
    "GITHUB_REPOSITORY",
    "GITHUB_REPOSITORY_ID",
    "GITHUB_REPOSITORY_OWNER",
    "GITHUB_REPOSITORY_OWNER_ID",
    "GITHUB_RETENTION_DAYS",
    "GITHUB_RUN_ATTEMPT",
    "GITHUB_RUN_ID",
    "GITHUB_RUN_NUMBER",
    "GITHUB_SERVER_URL",
    "GITHUB_SHA",
    "GITHUB_STEP_SUMMARY",
    "GITHUB_TRIGGERING_ACTOR",
    "GITHUB_WORKFLOW",
    "GITHUB_WORKFLOW_REF",
    "GITHUB_WORKFLOW_SHA",
    "GITHUB_WORKSPACE",
    "RUNNER_ARCH",
    "RUNNER_DEBUG",
    "RUNNER_ENVIRONMENT",
    "RUNNER_NAME",
    "RUNNER_OS",
    "RUNNER_TEMP",
    "RUNNER_TOOL_CACHE",
];
const EXAMPLE_NAMES: &[&str] = &[".env.example", ".env.sample", ".env.template"];

/// Set by the platform, a CI runner, npm or Cargo for every process, script
/// and build they run.
fn is_platform(name: &str) -> bool {
    PLATFORM.contains(&name)
        || ACTIONS.contains(&name)
        || WINDOWS.iter().any(|w| w.eq_ignore_ascii_case(name))
        || name.starts_with("npm_")
        || name.starts_with("CARGO_")
}

impl Check for Env {
    fn id(&self) -> &'static str {
        ID
    }
    fn title(&self) -> &'static str {
        "The environment is a declared interface"
    }
    fn description(&self) -> &'static str {
        "Env vars read but missing from .env.example; env reads outside the configured config boundary."
    }
    fn reads(&self) -> super::Reads {
        super::Reads::Code(&[super::Need::ENV_READS])
    }
    fn per_file(&self) -> bool {
        true
    }
    fn validate(&self, settings: &Map<String, Value>) -> Result<(), String> {
        for (key, value) in settings {
            if key != "boundary" {
                return Err(format!("{key}: unknown setting"));
            }
            if !value.as_array().is_some_and(|l| l.iter().all(Value::is_string)) {
                return Err("boundary: expected an array of globs".into());
            }
        }
        Ok(())
    }
    fn settings(&self) -> serde_json::Value {
        serde_json::json!({
            "boundary": list("The files where configuration enters the system; an env read anywhere else is a finding."),
        })
    }
    fn run(&self, ctx: &Ctx, settings: &Map<String, Value>) -> Vec<Output> {
        let boundary: Option<Vec<String>> = settings
            .get("boundary")
            .and_then(Value::as_array)
            .map(|l| l.iter().filter_map(Value::as_str).map(str::to_owned).collect());
        let mut examples = Examples::default();
        let mut reported = BTreeSet::new();
        let mut out = Vec::new();
        let read: Vec<&SourceFile> = ctx.files.iter().filter(|f| !f.is_test && f.scope != Scope::Tooling).collect();
        // Each file's reads are its own; what was reported carries from file to file.
        for (file, reads) in read.iter().zip(ctx.each(&read, reads)) {
            let example = examples.nearest(ctx.root, &file.rel);
            for (name, line) in reads {
                // npm and Cargo set these for every script and build they run.
                if is_platform(&name) {
                    continue;
                }
                if let Some(b) = boundary.as_ref().filter(|b| !matches_any(&file.rel, b)) {
                    let message = format!("{name} is read outside the config boundary ({})", b.join(", "));
                    out.push(Finding::new(ID, "outside-boundary", Severity::Medium, &file.rel, line, &name, &message));
                }
                let where_ = example.clone().unwrap_or_else(|| "(none)".to_owned());
                if reported.contains(&(where_.clone(), name.clone())) {
                    continue;
                }
                if example.as_ref().is_some_and(|e| examples.declared(ctx.root, e).contains(&name)) {
                    continue;
                }
                reported.insert((where_, name.clone()));
                out.push(undeclared(&name, &file.rel, line, example.as_deref()));
            }
        }
        out.into_iter().map(Output::Finding).collect()
    }
}

/// Reported against the `.env.example` (stable across which file happens to
/// read it first), pointing at the first read.
fn undeclared(name: &str, rel: &str, line: u32, example: Option<&str>) -> Finding {
    match example {
        Some(e) => {
            let message = format!("{name} is read (first at {rel}:{line}) but not listed in {e}");
            Finding::new(ID, "undeclared", Severity::Low, e, 0, name, &message)
        }
        None => {
            let message = format!("{name} is read but no .env.example covers this file");
            Finding::new(ID, "undeclared", Severity::Low, rel, line, name, &message)
        }
    }
}

/// Every variable `file` reads, with its 1-based line, in source order.
///
/// A pack where every variable reads alike (shell's `$NAME`) captures more:
/// `@local`, a name the file sets itself, in the statement `@sets` when
/// there is one; `@sources`, the file runs another file's code in its scope,
/// where any name may be set; `@script`, the file runs as a program of its
/// own rather than inside its caller's scope; and `@bare`, a read that is the
/// environment's only in a script that sources nothing and never sets it. A read with a fallback (`@name`) is the
/// environment's unless the file set the name before it: `X="${X:-a}"` reads
/// the environment, a later `${X:-b}` reads the file's `X`.
pub(crate) fn reads(file: &SourceFile) -> Vec<(String, u32)> {
    let Some(query) = file.pack.caps.text.and_then(|t| t.env_reads) else { return Vec::new() };
    let Some(tree) = file.parsed().tree.as_ref() else { return Vec::new() };
    let matches = captures(file.pack, &file.rel, tree, &file.text, query);
    let text = |n: &tree_sitter::Node| text_of(n, &file.text).to_owned();
    // Each name the file sets, and where the first statement setting it ends.
    let mut set: HashMap<String, usize> = HashMap::new();
    for m in &matches {
        if let Some(name) = m.get("local") {
            let end = m.get("sets").unwrap_or(name).end_byte();
            set.entry(text(&name)).and_modify(|e| *e = (*e).min(end)).or_insert(end);
        }
    }
    let alone =
        matches.iter().any(|m| m.get("script").is_some()) && !matches.iter().any(|m| m.get("sources").is_some());
    let named: Vec<_> = matches
        .iter()
        .filter_map(|m| m.get("name"))
        .filter(|n| set.get(&text(n)).is_none_or(|end| *end > n.start_byte()))
        .collect();
    let explicit: BTreeSet<usize> = matches.iter().filter_map(|m| m.get("name")).map(|n| n.start_byte()).collect();
    let bare = matches
        .iter()
        .filter_map(|m| m.get("bare"))
        .filter(|n| alone && !set.contains_key(&text(n)) && !explicit.contains(&n.start_byte()));
    let mut names: Vec<_> = named
        .into_iter()
        .chain(bare)
        .map(|n| (n.start_byte(), text(&n), n.start_position().row))
        .filter(|(_, name, _)| is_variable(name))
        .collect();
    names.sort();
    names.dedup();
    names.into_iter().map(|(_, name, row)| (name, u32::try_from(row + 1).unwrap_or(u32::MAX))).collect()
}

/// `[A-Z][A-Z0-9_]*`: the shape of a variable a deploy sets.
fn is_variable(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_ascii_uppercase())
        && chars.all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

/// The `.env.example` files of one run, found and read once each.
#[derive(Default)]
struct Examples {
    nearest: HashMap<String, Option<String>>,
    declared: HashMap<String, BTreeSet<String>>,
}

impl Examples {
    fn nearest(&mut self, root: &Path, rel: &str) -> Option<String> {
        let dir = rel.rsplit_once('/').map_or("", |(d, _)| d).to_owned();
        self.nearest.entry(dir.clone()).or_insert_with(|| nearest_example(root, &dir)).clone()
    }

    fn declared(&mut self, root: &Path, example: &str) -> &BTreeSet<String> {
        self.declared.entry(example.to_owned()).or_insert_with(|| {
            let text = std::fs::read_to_string(root.join(example)).unwrap_or_default();
            text.lines().filter_map(declares).collect()
        })
    }
}

fn nearest_example(root: &Path, dir: &str) -> Option<String> {
    let mut dir = dir;
    loop {
        for name in EXAMPLE_NAMES {
            let rel = if dir.is_empty() { (*name).to_owned() } else { format!("{dir}/{name}") };
            if root.join(&rel).is_file() {
                return Some(rel);
            }
        }
        if dir.is_empty() {
            return None;
        }
        dir = dir.rsplit_once('/').map_or("", |(d, _)| d);
    }
}

/// `NAME=`, `export NAME=`, or commented out as `# NAME=`: a documented optional.
fn declares(line: &str) -> Option<String> {
    let line = line.trim_start();
    let line = line.strip_prefix('#').unwrap_or(line).trim_start();
    let line = line.strip_prefix("export ").unwrap_or(line).trim_start();
    let (name, _) = line.split_once('=')?;
    let name = name.trim_end();
    is_variable(name).then(|| name.to_owned())
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_shell;
