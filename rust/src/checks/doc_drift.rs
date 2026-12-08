//! `doc-drift` (#19). A document can name only things that exist and still
//! describe them wrongly: the code under it moved on and nobody read the
//! document again. `doc-claims` cannot see that; history can. For each
//! document `doc-claims` reads, the files it names that the run reads, and
//! how much each changed in git since the document's own last commit.
//!
//! What does not count:
//!   - a lockfile, or a path the run does not read (excluded, generated,
//!     vendored): it changes on every install and is named only in passing;
//!   - a path given as an example (`e.g. src/a.ts`) or said to be absent or
//!     removed, read as `doc-claims` reads it;
//!   - another Markdown file: a document's drift is from the code;
//!   - a commit that only reformatted the path (`Edit::lines` is 0);
//!   - a commit that changed the document too: whoever made it had the
//!     document open, so it counts as reviewed.
//!
//! The history is the CLI's to read (`History`); without it, outside a
//! repository or in a clone too shallow to hold a document's last commit,
//! nothing is reported. Report-only, as `single-implementation` is, unless a
//! `ceiling` is set: whether a finding is real is not yet measured.
use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};

use super::context::{Ctx, History};
use super::decision_claims::claims::{self, Claim, What};
use super::decision_claims::{disowned, removes};
use super::doc_claims::{DEFAULT_FILES, ROOT_README, is_read, prose};
use super::documents::{Documents, is_markdown};
use super::fields::{Problems, integer, list};
use super::finding::{Finding, Severity};
use super::glob::matches_any;
use super::{Check, Output};
use crate::lang::markdown::{Block, Document};

#[cfg(test)]
mod tests;

pub struct DocDrift;

pub const ID: &str = "doc-drift";
const FILES: &str = "files";
const COMMITS: &str = "commits";
const CHURN: &str = "churn";
const IGNORE: &str = "ignore";
const CEILING: &str = "ceiling";
const DEFAULT_COMMITS: u64 = 10;
const DEFAULT_CHURN: u64 = 50;

impl Check for DocDrift {
    fn id(&self) -> &'static str {
        ID
    }
    fn title(&self) -> &'static str {
        "Documents moved on with the code they name"
    }
    fn description(&self) -> &'static str {
        "A document whose named files changed in many commits, or in much of their text, since the document itself last changed."
    }
    fn per_file(&self) -> bool {
        false
    }
    fn validate(&self, settings: &Map<String, Value>) -> Result<(), String> {
        let mut problems = Problems::default();
        problems.unknown(settings, &[FILES, COMMITS, CHURN, IGNORE, CEILING], "");
        problems.strings(settings, FILES, "");
        problems.strings(settings, IGNORE, "");
        for (key, least) in [(COMMITS, 1), (CHURN, 1), (CEILING, 0)] {
            let value = settings.get(key);
            if value.is_some_and(|v| v.as_u64().is_none_or(|n| n < least)) {
                problems.add(key, &format!("must be an integer of at least {least}"));
            }
        }
        problems.into_result(())
    }
    fn settings(&self) -> Value {
        serde_json::json!({
            FILES: list("Globs of the Markdown files read, in place of doc-claims' default (the agent instruction files and the root README.md). Specs in documents.specs are always read."),
            COMMITS: integer(1, "Report a named file that this many commits changed since the document last changed (default 10)."),
            CHURN: integer(1, "Or whose changes since then add up to this percentage of its lines (default 50)."),
            IGNORE: list("Globs of named files never judged: a generated file the run still reads."),
            CEILING: integer(0, "How many the repository may hold and the check only report; above it, a new one gates (default: none, report-only)."),
        })
    }
    fn run(&self, ctx: &Ctx, settings: &Map<String, Value>) -> Vec<Output> {
        let Some(history) = ctx.history else { return Vec::new() };
        let read: BTreeSet<String> =
            ctx.files.iter().map(|f| f.rel.clone()).chain(ctx.others.iter().cloned()).collect();
        let limits = Limits::of(settings);
        let ignore = strings(settings, IGNORE).unwrap_or_default();
        let mut found = Vec::new();
        for file in ctx.markdown.iter().filter(|d| reads(ctx.documents, settings, &d.rel)) {
            for (path, line) in named(&file.rel, file.doc(), &read) {
                if !matches_any(&path, &ignore) {
                    found.extend(drifted(history, &limits, &file.rel, &path, line));
                }
            }
        }
        let ceiling = settings.get(CEILING).and_then(Value::as_u64);
        let gates = ceiling.is_some_and(|c| u64::try_from(found.len()).unwrap_or(u64::MAX) > c);
        found
            .into_iter()
            .map(|mut f| {
                f.advisory = !gates;
                Output::Finding(f)
            })
            .collect()
    }
}

fn strings(settings: &Map<String, Value>, key: &str) -> Option<Vec<String>> {
    settings.get(key)?.as_array()?.iter().map(|v| v.as_str().map(str::to_owned)).collect()
}

/// Whether the document at `rel` is one the check reads: `doc-claims`'
/// documents, or the ones `files` names.
pub fn reads(documents: &Documents, settings: &Map<String, Value>, rel: &str) -> bool {
    let given = strings(settings, FILES);
    let files = given.clone().unwrap_or_else(|| DEFAULT_FILES.map(str::to_owned).to_vec());
    let named = matches_any(rel, &files) || documents.is_spec(rel) || (given.is_none() && rel == ROOT_README);
    named && is_read(documents, rel)
}

/// The files of `files` the document at `rel` names, each with the line it
/// is first named on. Not a lockfile, not another document, not an example,
/// and not one the document says is absent or removed.
pub fn named(rel: &str, doc: &Document, files: &BTreeSet<String>) -> BTreeMap<String, u32> {
    let dir = rel.rsplit_once('/').map_or("", |(dir, _)| dir);
    let mut out = BTreeMap::new();
    for (block, heading) in prose(doc) {
        if removes(block) || heading.is_some_and(removes) {
            continue;
        }
        for claim in claims::of(block, dir) {
            if disowned(block, &claim) || example(block, &claim) {
                continue;
            }
            let Some(path) = file_of(&claim, files) else { continue };
            if !is_markdown(&path) && !lockfile(&path) {
                out.entry(path).or_insert(claim.line);
            }
        }
    }
    out
}

/// The file of `files` a claim names, read from the root or the document's folder.
fn file_of(claim: &Claim, files: &BTreeSet<String>) -> Option<String> {
    match &claim.what {
        What::Path { candidates } | What::Invoked { candidates } => {
            candidates.iter().map(|(path, _)| path).find(|p| files.contains(*p)).cloned()
        }
        What::Link { target } => files.contains(target).then(|| target.clone()),
        _ => None,
    }
}

/// Words that, just before a name, say it stands for any such file.
const EXAMPLE: [&str; 6] = ["e.g.", "eg", "for example", "for instance", "such as", "like"];

fn example(block: &Block, claim: &Claim) -> bool {
    let before = block.text.get(..claim.at).unwrap_or_default().to_lowercase();
    let before = before.trim_end_matches(['`', '[', ' ', '(', ',', ':']);
    let whole = |w: &&str| {
        let head = before.strip_suffix(*w);
        head.is_some_and(|h| !h.ends_with(char::is_alphanumeric))
    };
    EXAMPLE.iter().any(whole)
}

/// A package manager's lockfile, by the names the managers give them: it
/// changes whenever a dependency does, and a document only mentions it.
fn lockfile(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    let suffixed = [".lock", ".lockb", "-lock.json", "-lock.yaml", "-lock.yml", ".lockfile"];
    let exact = ["go.sum", "npm-shrinkwrap.json", "Package.resolved", "Manifest.toml"];
    suffixed.iter().any(|s| name.ends_with(s)) || exact.contains(&name)
}

struct Limits {
    commits: u64,
    churn: u64,
}

impl Limits {
    fn of(settings: &Map<String, Value>) -> Limits {
        let get = |key: &str, default: u64| settings.get(key).and_then(Value::as_u64).unwrap_or(default);
        Limits { commits: get(COMMITS, DEFAULT_COMMITS), churn: get(CHURN, DEFAULT_CHURN) }
    }
}

/// A finding when `path` changed past a limit after `doc`'s last commit.
fn drifted(history: &History, limits: &Limits, doc: &str, path: &str, line: u32) -> Option<Finding> {
    let since = *history.last.get(doc)?;
    let edits = history.edits.get(path)?.iter().filter(|e| e.at > since && e.lines > 0);
    let (commits, changed) = edits.fold((0u64, 0u64), |(n, sum), e| (n + 1, sum.saturating_add(e.lines)));
    let size = history.lines.get(path).copied().unwrap_or(0).max(1);
    let share = changed.saturating_mul(100) / size;
    if commits == 0 || (commits < limits.commits && share < limits.churn) {
        return None;
    }
    let message = format!(
        "`{path}` changed in {commits} commit(s), {share} % of its lines, since this document last changed: read the two together and correct the document; any commit that changes it marks it read."
    );
    Some(Finding::new(ID, "drift", Severity::Low, doc, line, path, &message))
}
