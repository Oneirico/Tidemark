//! `property-runs` (#22). A property test is as strong as the inputs it tries,
//! and how many it tries is written in the test: `fc.assert(p, { numRuns: 5 })`,
//! `@settings(max_examples=5)`, `ProptestConfig::with_cases(5)`. Lowering it
//! turns a failing property green the way deleting an assertion does, and no
//! other check reads it.
//!
//! Only a number is judged. A count read from the environment or a profile is
//! the one CI sets, which is where it belongs; no count is the library's own
//! default. The key is the test the count belongs to, or the setting's name
//! outside a test, never the number: raising 5 to 50 must not be a new finding.
use serde_json::{Map, Value};
use tree_sitter::Node;

use super::context::Ctx;
use super::fields::integer;
use super::finding::{Finding, Severity};
use super::size::{Setting, limit, validate_settings};
use super::{Check, Output};
use crate::lang::testing::{Test, tests_of};
use crate::lang::{captures, text_of};

pub struct PropertyRuns;

const ID: &str = "property-runs";
/// fast-check's and Hypothesis's default; proptest's is 256.
const MIN_RUNS: (&str, u64) = ("minRuns", 100);

impl Check for PropertyRuns {
    fn id(&self) -> &'static str {
        ID
    }
    fn title(&self) -> &'static str {
        "Property tests try enough inputs"
    }
    fn description(&self) -> &'static str {
        "A property test's run count written below a floor: fast-check's numRuns, Hypothesis's max_examples, proptest's cases."
    }
    fn reads(&self) -> super::Reads {
        super::Reads::Code(&[super::Need::PROPERTY_RUNS])
    }
    fn per_file(&self) -> bool {
        true
    }
    fn by_chunk(&self) -> bool {
        true
    }
    fn validate(&self, settings: &Map<String, Value>) -> Result<(), String> {
        validate_settings(settings, &[(MIN_RUNS.0, Setting::Limit)])
    }
    fn settings(&self) -> Value {
        let what = format!("The fewest runs a property may set as a number (default {}).", MIN_RUNS.1);
        serde_json::json!({ MIN_RUNS.0: integer(1, &what) })
    }
    fn run(&self, ctx: &Ctx, settings: &Map<String, Value>) -> Vec<Output> {
        let floor = limit(settings, MIN_RUNS);
        let mut out = Vec::new();
        for file in ctx.files.iter().filter(|f| f.is_test) {
            let Some(query) = file.pack.caps.testing.and_then(|t| t.runs) else { continue };
            let Some(tree) = &file.parsed().tree else { continue };
            let tests = tests_of(file.pack, tree, &file.text);
            for m in captures(file.pack, &file.rel, tree, &file.text, query) {
                let (Some(runs), Some(name)) = (m.get("runs"), m.get("name")) else { continue };
                let Some(count) = count(text_of(&runs, &file.text)).filter(|n| *n < floor) else { continue };
                let setting = text_of(&name, &file.text);
                let key = owner(&tests, &runs).unwrap_or(setting);
                let line = u32::try_from(runs.start_position().row.saturating_add(1)).unwrap_or(u32::MAX);
                let message = format!(
                    "{setting} is {count}, below the floor of {floor}: a property that tries fewer inputs finds fewer bugs — set the count where the suite runs, or raise it"
                );
                let f = Finding::new(ID, "few-runs", Severity::Medium, &file.rel, line, key, &message);
                out.push(Output::Finding(f));
            }
        }
        out
    }
}

/// A count as written: `1_000`, Rust's `100u32`, JavaScript's `1e3`. Anything
/// else (hexadecimal, a fraction) is not read rather than read wrongly.
fn count(literal: &str) -> Option<u64> {
    let written: String = literal.chars().filter(|c| *c != '_').collect();
    let digits = written.len() - written.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let (number, rest) = written.split_at(digits);
    if rest.is_empty() || rest.starts_with(['u', 'i']) {
        return number.parse().ok();
    }
    let n = written.parse::<f64>().ok().filter(|n| n.fract() == 0.0 && *n >= 0.0)?;
    format!("{n:.0}").parse().ok()
}

/// The innermost test whose definition holds `at`, its decorators and
/// attributes included (`@settings(…)` above a `def`, `#[proptest(…)]`
/// above a `fn`).
fn owner<'a>(tests: &'a [Test], at: &Node) -> Option<&'a str> {
    tests
        .iter()
        .filter_map(|t| {
            let (from, to) = span(t.node);
            let holds = from <= at.start_byte() && at.end_byte() <= to;
            holds.then_some((to.saturating_sub(from), t.name.as_deref()?))
        })
        .min_by_key(|(size, _)| *size)
        .map(|(_, name)| name)
}

/// Where a test's definition starts and ends: from its first decorator or
/// attribute, over comments between them.
fn span(node: Node) -> (usize, usize) {
    if let Some(decorated) = node.parent().filter(|p| p.kind() == "decorated_definition") {
        return (decorated.start_byte(), decorated.end_byte());
    }
    let mut from = node.start_byte();
    let mut at = node.prev_sibling();
    while let Some(sibling) = at {
        match sibling.kind() {
            "attribute_item" => from = sibling.start_byte(),
            "line_comment" | "block_comment" => {}
            _ => break,
        }
        at = sibling.prev_sibling();
    }
    (from, node.end_byte())
}

#[cfg(test)]
mod tests;
