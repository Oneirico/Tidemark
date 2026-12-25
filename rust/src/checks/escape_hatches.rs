//! `escape-hatches`: every way to make a gate pass without satisfying it — a
//! suppressed lint, an ignored type, a skipped test, an `any`. Each is a
//! decision someone deferred. Counted per file and kind, and ratcheted like
//! everything else: the count may only fall. Tests ARE scanned: a skipped test
//! lives in a test file.
//!
//! A hatch written as a comment directive is matched in comments only, and a
//! hatch written as code is matched as nodes, so a string that merely mentions
//! one (a fixture, this check's own messages) is not one.
use std::collections::{BTreeSet, HashMap};

use regex::Regex;
use serde_json::{Map, Value};

use super::context::{Ctx, SourceFile};
use super::finding::{Finding, Severity};
use super::{Check, Output};
use crate::lang::text::{Hatch, Level, Site, each_node};
use crate::lang::{self, captures};

pub struct EscapeHatches;

const ID: &str = "escape-hatches";

impl Check for EscapeHatches {
    fn id(&self) -> &'static str {
        ID
    }
    fn title(&self) -> &'static str {
        "Escape hatches are counted"
    }
    fn description(&self) -> &'static str {
        "Lint and type suppressions, skipped and focused tests, `any` — counted per file, ratcheted so the count only falls."
    }
    fn reads(&self) -> super::Reads {
        super::Reads::Code(&[super::Need::TEXT])
    }
    fn per_file(&self) -> bool {
        true
    }
    fn by_chunk(&self) -> bool {
        true
    }
    fn validate(&self, settings: &Map<String, Value>) -> Result<(), String> {
        for (key, value) in settings {
            if key != "ignore" {
                return Err(format!("{key}: unknown setting"));
            }
            let kinds = kinds();
            let Some(list) = value.as_array() else { return Err("ignore: expected an array of hatch kinds".into()) };
            for item in list {
                match item.as_str() {
                    Some(kind) if kinds.contains(kind) => {}
                    _ => {
                        return Err(format!(
                            "ignore: {item} is not a hatch kind ({})",
                            Vec::from_iter(kinds).join(", ")
                        ));
                    }
                }
            }
        }
        Ok(())
    }
    fn settings(&self) -> serde_json::Value {
        serde_json::json!({
            "ignore": {
                "type": "array",
                "items": { "enum": Vec::from_iter(kinds()) },
                "description": "Hatch kinds this repository does not count.",
            },
        })
    }
    fn run(&self, ctx: &Ctx, settings: &Map<String, Value>) -> Vec<Output> {
        let ignored: BTreeSet<&str> = settings
            .get("ignore")
            .and_then(Value::as_array)
            .map(|l| l.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        let mut patterns = Patterns::default();
        let mut out = Vec::new();
        for file in ctx.files {
            out.extend(scan(file, &ignored, &mut patterns).into_iter().map(Output::Finding));
        }
        out
    }
}

/// What a language's level is worth as a finding's severity.
pub(crate) fn severity(level: Level) -> Severity {
    match level {
        Level::High => Severity::High,
        Level::Medium => Severity::Medium,
        Level::Low => Severity::Low,
    }
}

/// Every kind any pack knows, sorted.
fn kinds() -> BTreeSet<&'static str> {
    lang::packs().iter().filter_map(|p| p.caps.text).flat_map(|t| t.hatches.iter().map(|h| h.kind)).collect()
}

/// Comment patterns, compiled once per run.
#[derive(Default)]
struct Patterns(HashMap<&'static str, Option<Regex>>);

impl Patterns {
    fn get(&mut self, src: &'static str) -> Option<&Regex> {
        self.0.entry(src).or_insert_with(|| Regex::new(src).ok()).as_ref()
    }
}

fn scan(file: &SourceFile, ignored: &BTreeSet<&str>, patterns: &mut Patterns) -> Vec<Finding> {
    let Some(cap) = file.pack.caps.text else { return Vec::new() };
    let Some(tree) = file.parsed().tree.as_ref() else { return Vec::new() };
    let hatches: Vec<&Hatch> = cap.hatches.iter().filter(|h| !ignored.contains(h.kind)).collect();
    // (row, index in `hatches`): one per line and kind, as a line is what a waiver names.
    let mut hits: BTreeSet<(usize, usize)> = BTreeSet::new();
    let comments: Vec<_> = captures(file.pack, &file.rel, tree, &file.text, cap.comments)
        .iter()
        .filter_map(|m| m.get("comment"))
        .collect();
    for (i, hatch) in hatches.iter().enumerate() {
        match hatch.site {
            Site::Comment(src) => {
                let Some(re) = patterns.get(src) else { continue };
                for comment in &comments {
                    let body = file.text.get(comment.byte_range()).unwrap_or_default();
                    for m in re.find_iter(body) {
                        let above = body.get(..m.start()).unwrap_or_default().matches('\n').count();
                        hits.insert((comment.start_position().row + above, i));
                    }
                }
            }
            Site::Directive(is) => {
                hits.extend(comments.iter().filter(|n| is(n, &file.text)).map(|n| (n.start_position().row, i)));
            }
            Site::Query(q) => {
                for m in captures(file.pack, &file.rel, tree, &file.text, q) {
                    hits.extend(m.get("hatch").map(|n| (n.start_position().row, i)));
                }
            }
            Site::Node(is) => each_node(tree, |n| {
                if is(&n, &file.text) {
                    hits.insert((n.start_position().row, i));
                }
            }),
        }
    }
    hits.into_iter()
        .filter_map(|(row, i)| {
            let h = hatches.get(i)?;
            let line = u32::try_from(row + 1).unwrap_or(u32::MAX);
            Some(Finding::new(ID, h.kind, severity(h.level), &file.rel, line, h.kind, h.what))
        })
        .collect()
}

#[cfg(test)]
pub(crate) mod testkit;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_directives;
