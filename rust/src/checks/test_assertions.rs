//! `test-assertions` (#22). A test with no assertion passes forever and proves
//! only that the code did not throw; generated suites produce them — a body
//! that calls the function and stops, or `expect(x).toBeDefined()` on a value
//! that was just built.
//!
//!   none     no assertion in the test's body — medium;
//!   trivial  only assertions that cannot fail usefully (`toBeDefined()`,
//!            `toBeTruthy()`, `assert True`, `assert.ok(true)`) — low;
//!   replaced a later function of the same name takes the test's place, so it
//!            never runs — medium (Python, #168);
//!   caught   every assertion is in a `try` that swallows its failure —
//!            medium (Python, #168; JavaScript and TypeScript, #184);
//!   on-error every assertion is in an error handler, so that none runs when
//!            nothing is thrown — medium (Python, JavaScript and TypeScript, #223);
//!   unfinished an assertion is written and never made (`expect(x);`) —
//!            medium (JavaScript and TypeScript, #219);
//!   unawaited an assertion is a promise the test does not wait for, or is in
//!            an async helper of the file's that it does not wait for — medium
//!            (JavaScript and TypeScript, #213; Python, #225).
//!
//! A test is reported once, as the first of these that it is.
//!
//! Julia's tests are assertions (`@test`), so there is nothing to check.
//! Helpers that assert on a test's behalf are named in `assertions` — and
//! found on their own when they live in the test file: a local function whose
//! body asserts is an assertion wherever a test calls it, as is one that calls
//! such a helper — or in a module the test file imports (`imported`).
use std::collections::HashSet;

use regex::Regex;
use tree_sitter::{Node, Tree};

use super::context::{Ctx, SourceFile};
use super::fields::list;
use super::finding::{Finding, Severity};
use super::{Check, Output};
use crate::lang::functions::{ANONYMOUS, functions_of};
use crate::lang::testing::{Asserts, Test, chain_of, tests_of};
use crate::lang::{Captures, Span, captures, text_of};
pub use imported::Imported;

pub struct TestAssertions;

const ID: &str = "test-assertions";
pub(super) const SETTING: &str = "assertions";

impl Check for TestAssertions {
    fn id(&self) -> &'static str {
        ID
    }
    fn title(&self) -> &'static str {
        "Every test asserts something"
    }
    fn description(&self) -> &'static str {
        "Tests with no assertion, only assertions that cannot fail usefully, whose failure a `try` swallows, that run only when an error is thrown, that are never made or that the test does not wait for, and tests a later function of the same name replaces."
    }
    fn reads(&self) -> super::Reads {
        super::Reads::Code(&[super::Need::ASSERTS])
    }
    fn per_file(&self) -> bool {
        true
    }
    // Not by chunk: a test file's helpers may live in a file of another chunk.
    fn validate(&self, settings: &serde_json::Map<String, serde_json::Value>) -> Result<(), String> {
        for (key, value) in settings {
            if key != SETTING {
                return Err(format!("{key}: unknown setting"));
            }
            let list = value.as_array().ok_or_else(|| format!("{key}: expected an array of regular expressions"))?;
            for item in list {
                let pattern =
                    item.as_str().ok_or_else(|| format!("{key}: expected an array of regular expressions"))?;
                helper_pattern(pattern).map_err(|e| format!("{key}: {pattern}: {e}"))?;
            }
        }
        Ok(())
    }
    fn settings(&self) -> serde_json::Value {
        serde_json::json!({
            (SETTING): list("Regular expressions naming helpers that assert on a test's behalf, e.g. \"expectSnapshot\"."),
        })
    }
    fn run(&self, ctx: &Ctx, settings: &serde_json::Map<String, serde_json::Value>) -> Vec<Output> {
        let configured = configured(settings);
        let all: Vec<&SourceFile> = ctx.files.iter().collect();
        let imported = Imported::of(&all, &configured, ctx.workers);
        let tests: Vec<&SourceFile> = all.into_iter().filter(|f| f.is_test).collect();
        let judged = ctx.each(&tests, |file| {
            let Some(asserts) = file.pack.caps.testing.and_then(|c| c.asserts) else { return Vec::new() };
            let Some(tree) = &file.parsed().tree else { return Vec::new() };
            judge(file, tree, asserts, &configured, &imported.of_file(&file.rel))
        });
        judged.into_iter().flatten().map(Output::Finding).collect()
    }
}

/// A configured helper, called bare or as a method: `expectSnapshot(…)`, `t.expectSnapshot(…)`.
pub(super) fn helper_pattern(pattern: &str) -> Result<Regex, regex::Error> {
    Regex::new(&format!(r"^(?:.*\.)?(?:{pattern})$"))
}

/// A call, or a node that asserts by itself.
struct Site<'t> {
    node: Node<'t>,
    /// What it calls, whitespace removed; None for a node that asserts by itself.
    callee: Option<String>,
}

/// What counts as an assertion in one file.
struct Rules<'a> {
    callee: Regex,
    configured: &'a [Regex],
    helpers: HashSet<String>,
}

impl Rules<'_> {
    fn asserts(&self, site: &Site) -> bool {
        let Some(callee) = &site.callee else { return true };
        let last = callee.rsplit(['.', ':']).next().unwrap_or(callee);
        self.callee.is_match(callee)
            || self.configured.iter().any(|r| r.is_match(callee))
            || self.helpers.contains(last)
    }
}

/// A test, and its assertions: each whole chain, and its text, whitespace collapsed.
pub(super) struct Asserted<'t> {
    pub test: Test<'t>,
    pub said: Vec<String>,
    nodes: Vec<Node<'t>>,
}

/// Every test with a body, and what it asserts — directly, or through a
/// helper in the file, one it imports (`imported`, by name), or one
/// `configured` names (`test-mocks` reads it too).
pub(super) fn asserted<'t>(
    file: &SourceFile,
    tree: &'t Tree,
    asserts: &Asserts,
    configured: &[Regex],
    imported: &HashSet<String>,
) -> Vec<Asserted<'t>> {
    let tests: Vec<_> = tests_of(file.pack, tree, &file.text).into_iter().filter(|t| t.body.is_some()).collect();
    let (Some(_), Ok(callee)) = (tests.first(), Regex::new(asserts.callee)) else { return Vec::new() };
    let sites = Sites::of(file, tree, asserts);
    let functions = local_functions(file, tree);
    let mut rules = Rules { callee: callee.clone(), configured, helpers: imported.clone() };
    rules.helpers.extend(own_helpers(&functions, &sites, Rules { callee, configured, helpers: imported.clone() }));
    let mut out = Vec::new();
    for test in tests {
        let Some(body) = test.body else { continue };
        let mut seen = HashSet::new();
        let nodes: Vec<Node> = sites
            .within(Span::of(&body))
            .filter(|s| rules.asserts(s))
            .map(|s| chain_of(s.node))
            .filter(|c| seen.insert(c.id()))
            .collect();
        let said = nodes.iter().map(|n| collapse(text_of(n, &file.text))).collect();
        out.push(Asserted { test, said, nodes });
    }
    out
}

/// The settings' helpers, as `helper_pattern`s.
pub fn configured(settings: &serde_json::Map<String, serde_json::Value>) -> Vec<Regex> {
    settings
        .get(SETTING)
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|v| helper_pattern(v.as_str()?).ok())
        .collect()
}

/// Per test with a body in `file`: its name, and whether this check reports
/// it (it asserts nothing, or nothing that can fail usefully). Coverage reads
/// it to find code only such tests run (#106); `imported` is
/// `Imported::of` the run's files.
pub fn assertion_free(
    file: &SourceFile,
    settings: &serde_json::Map<String, serde_json::Value>,
    imported: &Imported,
) -> Vec<(String, bool)> {
    let Some(asserts) = file.pack.caps.testing.and_then(|c| c.asserts) else { return Vec::new() };
    let (Some(tree), Ok(trivial)) = (&file.parsed().tree, Regex::new(asserts.trivial)) else { return Vec::new() };
    let configured = configured(settings);
    let named = asserted(file, tree, asserts, &configured, &imported.of_file(&file.rel))
        .into_iter()
        .filter_map(|a| Some((a.test.name?, a.said)));
    named.map(|(name, said)| (name, said.iter().all(|s| trivial.is_match(s)))).collect()
}

fn judge(
    file: &SourceFile,
    tree: &Tree,
    asserts: &Asserts,
    configured: &[Regex],
    imported: &HashSet<String>,
) -> Vec<Finding> {
    let Ok(trivial) = Regex::new(asserts.trivial) else { return Vec::new() };
    // Read once a file: a test's own look at it would be quadratic.
    let known = Known::of(file, tree);
    let mut out = Vec::new();
    for Asserted { test, said, nodes } in asserted(file, tree, asserts, configured, imported) {
        let name = test.name.clone().unwrap_or_else(|| "<unnamed>".to_owned());
        let line = line_of(&test.node);
        let finding =
            |rule, severity, message: String| Finding::new(ID, rule, severity, &file.rel, line, &name, &message);
        if said.is_empty() {
            let message =
                format!("\"{name}\" asserts nothing — it passes whatever the code does, as long as it does not throw");
            out.push(finding("none", Severity::Medium, message));
        } else if said.iter().all(|s| trivial.is_match(s)) {
            let what: String = said.first().map(|s| s.chars().take(60).collect()).unwrap_or_default();
            let message = format!("\"{name}\" asserts only what cannot fail usefully ({what})");
            out.push(finding("trivial", Severity::Low, message));
        } else {
            let real = nodes.iter().zip(&said).filter(|(_, s)| !trivial.is_match(s)).map(|(n, _)| *n).collect();
            if let Some((rule, why)) = hollow(file, &test, real, &nodes, &known) {
                out.push(finding(rule, Severity::Medium, format!("\"{name}\" {why}")));
            } else if let Some((at, said)) = nodes.iter().zip(&said).find(|(n, _)| known.unfinished.contains(&n.id())) {
                let what: String = said.chars().take(60).collect();
                let message = format!("\"{name}\" never finishes `{what}`, so it checks nothing; call a matcher on it");
                out.push(Finding { line: line_of(at), ..finding("unfinished", Severity::Medium, message) });
            } else if let Some((at, said)) = unawaited(file, &nodes, &said, &known) {
                let what: String = said.chars().take(60).collect();
                let message =
                    format!("\"{name}\" does not wait for `{what}`, so it can pass before that is decided; await it");
                out.push(Finding { line: line_of(at), ..finding("unawaited", Severity::Medium, message) });
            }
        }
    }
    out
}

fn line_of(node: &Node) -> u32 {
    u32::try_from(node.start_position().row.saturating_add(1)).unwrap_or(u32::MAX)
}

/// The first assertion the test does not wait for, and what it says.
fn unawaited<'n, 't>(
    file: &SourceFile,
    nodes: &'n [Node<'t>],
    said: &'n [String],
    known: &Known,
) -> Option<(&'n Node<'t>, &'n String)> {
    let is = file.pack.caps.testing?.hollow?.unawaited;
    nodes.iter().zip(said).find(|(node, _)| {
        known.adrift.contains(&node.id()) || is.is_some_and(|is| is(**node, &file.text, &known.names))
    })
}

/// Why a test cannot fail though its assertions (`real`) could, where its
/// language says: (rule, why).
fn hollow(
    file: &SourceFile,
    test: &Test,
    real: Vec<Node>,
    all: &[Node],
    known: &Known,
) -> Option<(&'static str, &'static str)> {
    let cap = file.pack.caps.testing?.hollow?;
    if known.replaced.contains(&test.node.id()) {
        return Some(("replaced", "never runs — a later function of the same name replaces it; rename one of them"));
    }
    if (cap.caught)(test.body?, &real, &file.text, &known.names) {
        return Some((
            "caught",
            "cannot fail — every assertion is in a `try` that swallows its failure; let the failure out of the handler",
        ));
    }
    (cap.on_error)(test.body?, all, &file.text).then_some((
        "on-error",
        "asserts only when an error is thrown, and passes when none is; assert that one is thrown, or fail after the call",
    ))
}

/// What `hollow` asks of the whole file.
struct Known<'f> {
    /// What the file calls the things that decide whether its assertions throw.
    names: HashSet<&'f str>,
    /// The functions a later one replaces, by node id.
    replaced: HashSet<usize>,
    /// The assertions never made, by the id of their whole chain.
    unfinished: HashSet<usize>,
    /// The calls of the file's own async functions nothing waits for, by node id.
    adrift: HashSet<usize>,
}

impl<'f> Known<'f> {
    fn of(file: &'f SourceFile, tree: &Tree) -> Known<'f> {
        let cap = file.pack.caps.testing.and_then(|c| c.hollow);
        let queries = cap.map_or(&[][..], |c| c.names);
        let found: Vec<_> = queries.iter().flat_map(|q| captures(file.pack, &file.rel, tree, &file.text, q)).collect();
        Known {
            names: found.iter().filter_map(|m| Some(text_of(&m.get("name")?, &file.text))).collect(),
            replaced: cap.and_then(|c| c.replaced).map(|of| of(tree, &file.text)).unwrap_or_default(),
            adrift: cap.and_then(|c| c.adrift).map(|of| of(tree, &file.text)).unwrap_or_default(),
            unfinished: cap.and_then(|c| c.unfinished).map(|of| of(tree, &file.text)).unwrap_or_default(),
        }
    }
}

/// A file's sites by where they start, so that a test looks at its own only.
struct Sites<'t>(Vec<Site<'t>>);

impl<'t> Sites<'t> {
    fn of(file: &SourceFile, tree: &'t Tree, asserts: &Asserts) -> Sites<'t> {
        let site = |m: &Captures<'t>| {
            if let Some(node) = m.get("assert") {
                return Some(Site { node, callee: None });
            }
            let callee = m.get("callee")?;
            let callee = text_of(&callee, &file.text).split_whitespace().collect();
            Some(Site { node: m.get("call")?, callee: Some(callee) })
        };
        let found = captures(file.pack, &file.rel, tree, &file.text, asserts.query);
        let mut sites: Vec<Site> = found.iter().filter_map(site).collect();
        sites.sort_by_key(|s| s.node.start_byte());
        Sites(sites)
    }

    /// Those in `span`.
    fn within(&self, span: Span) -> impl Iterator<Item = &Site<'t>> {
        let first = self.0.partition_point(|s| s.node.start_byte() < span.start_byte);
        let started = self.0.iter().skip(first).take_while(move |s| s.node.start_byte() <= span.end_byte);
        started.filter(move |s| s.node.end_byte() <= span.end_byte)
    }
}

/// The file's named functions, by last name, and their bodies; not tests.
fn local_functions(file: &SourceFile, tree: &Tree) -> Vec<(String, Span)> {
    functions_of(file.pack, tree, &file.text)
        .into_iter()
        .filter(|f| f.name != ANONYMOUS && !f.name.starts_with("test"))
        .map(|f| (f.name.rsplit(['.', ':']).next().unwrap_or(&f.name).to_owned(), f.body))
        .collect()
}

/// Which of `functions` assert, directly or through each other, or through
/// a helper `rules` already knows.
fn own_helpers(functions: &[(String, Span)], sites: &Sites, mut rules: Rules) -> HashSet<String> {
    let mut own = HashSet::new();
    // Each pass adds at least one name, or stops: it ends.
    loop {
        let more: Vec<String> = functions
            .iter()
            .filter(|(name, body)| !own.contains(name) && sites.within(*body).any(|s| rules.asserts(s)))
            .map(|(name, _)| name.clone())
            .collect();
        if more.is_empty() {
            return own;
        }
        rules.helpers.extend(more.iter().cloned());
        own.extend(more);
    }
}

fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

mod imported;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_adrift;
#[cfg(test)]
mod tests_caught;
#[cfg(test)]
mod tests_hollow;
#[cfg(test)]
mod tests_on_error;
#[cfg(test)]
mod tests_unawaited;
#[cfg(test)]
mod tests_unfinished;
