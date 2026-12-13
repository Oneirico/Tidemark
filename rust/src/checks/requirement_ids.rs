//! `requirement-ids` (#150). A spec's requirements carry an id the
//! repository names the shape of (`REQ-12`); a test says which it proves by
//! naming it. Then two links are checked, both ways:
//!
//!   untested             a requirement no test names: report-only, since a
//!                        requirement is written before its test;
//!   unknown-requirement  a test naming an id no spec has: the requirement
//!                        was renamed or removed, and the test proves nothing.
//!
//! A requirement is an id in a heading or a list item of the specs
//! `documents.specs` names, outside a section whose heading says it is removed.
//! A test names an id anywhere in its text. Off until `ids` is set.
use std::collections::{BTreeMap, BTreeSet};

use regex::Regex;
use serde_json::{Map, Value};

use super::context::Ctx;
use super::fields::Problems;
use super::finding::{Finding, Severity};
use super::{Check, Output};
use crate::lang::markdown::{Document, Kind};

#[cfg(test)]
mod tests;

pub struct RequirementIds;

const ID: &str = "requirement-ids";
const IDS: &str = "ids";
/// A heading with one of these words opens requirements that are gone.
const REMOVED: [&str; 4] = ["removed", "retired", "deprecated", "withdrawn"];

impl Check for RequirementIds {
    fn id(&self) -> &'static str {
        ID
    }
    fn title(&self) -> &'static str {
        "Each requirement has a test that names it"
    }
    fn description(&self) -> &'static str {
        "A spec requirement whose id no test names, and a test naming a requirement id no spec has."
    }
    fn reads(&self) -> super::Reads {
        super::Reads::Code(&[])
    }
    fn per_file(&self) -> bool {
        false
    }
    fn validate(&self, settings: &Map<String, Value>) -> Result<(), String> {
        let mut problems = Problems::default();
        problems.unknown(settings, &[IDS], "");
        if let Some(pattern) = problems.string(settings, IDS, "") {
            problems.regex(&pattern, IDS);
        }
        problems.into_result(())
    }
    fn settings(&self) -> Value {
        serde_json::json!({
            IDS: { "type": "string", "description": "A pattern a requirement id matches, e.g. `\\bREQ-\\d+\\b`. Off until set." },
        })
    }
    fn run(&self, ctx: &Ctx, settings: &Map<String, Value>) -> Vec<Output> {
        let Some(re) = settings.get(IDS).and_then(Value::as_str).and_then(|p| Regex::new(p).ok()) else {
            return Vec::new();
        };
        let required = required(ctx, &re);
        let (named, mut out) = named_by_tests(ctx, &re, &required);
        for (id, (file, line)) in required.iter().filter(|(id, _)| !named.contains(*id)) {
            let message = format!("No test names {id}: write the test that proves it, and name the requirement in it.");
            let mut f = Finding::new(ID, "untested", Severity::Low, file, *line, &format!("untested:{id}"), &message);
            f.advisory = true;
            out.push(f);
        }
        out.into_iter().map(Output::Finding).collect()
    }
}

/// Each requirement id, with the spec and line that first states it.
fn required(ctx: &Ctx, re: &Regex) -> BTreeMap<String, (String, u32)> {
    let mut out: BTreeMap<String, (String, u32)> = BTreeMap::new();
    for spec in ctx.markdown.iter().filter(|d| ctx.documents.is_spec(&d.rel)) {
        for (id, line) in requirements(spec.doc(), re) {
            out.entry(id).or_insert_with(|| (spec.rel.clone(), line));
        }
    }
    out
}

/// Every id the tests name, and a finding for each that no spec has.
fn named_by_tests(
    ctx: &Ctx,
    re: &Regex,
    required: &BTreeMap<String, (String, u32)>,
) -> (BTreeSet<String>, Vec<Finding>) {
    let mut named = BTreeSet::new();
    let mut out = Vec::new();
    for test in ctx.files.iter().filter(|f| f.is_test) {
        let mut seen = BTreeSet::new();
        let ids = test.raw.iter().enumerate().flat_map(|(i, line)| re.find_iter(line).map(move |m| (i, m.as_str())));
        for (i, id) in ids {
            named.insert(id.to_owned());
            if !required.contains_key(id) && seen.insert(id.to_owned()) {
                out.push(unknown(&test.rel, u32::try_from(i + 1).unwrap_or(u32::MAX), id));
            }
        }
    }
    (named, out)
}

fn unknown(file: &str, line: u32, id: &str) -> Finding {
    let message = format!("The test names {id}, which no spec has: name the requirement it proves now, or remove it.");
    Finding::new(
        ID,
        "unknown-requirement",
        Severity::Medium,
        file,
        line,
        &format!("unknown-requirement:{id}"),
        &message,
    )
}

/// Each id in a heading or list item, with its line, outside removed sections.
fn requirements(doc: &Document, re: &Regex) -> Vec<(String, u32)> {
    let mut removed_at: Option<u8> = None;
    let mut out = Vec::new();
    for block in &doc.blocks {
        if let Kind::Heading { level } = block.kind {
            if removed_at.is_some_and(|r| level <= r) {
                removed_at = None;
            }
            let lower = block.plain.to_lowercase();
            if removed_at.is_none() && REMOVED.iter().any(|w| lower.contains(w)) {
                removed_at = Some(level);
                continue;
            }
        }
        let counted = matches!(block.kind, Kind::Heading { .. } | Kind::Item { .. });
        if counted && removed_at.is_none() {
            out.extend(re.find_iter(&block.plain).map(|m| (m.as_str().to_owned(), block.lines.start)));
        }
    }
    out
}
