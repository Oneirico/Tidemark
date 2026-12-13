//! `test-mirror` (#85). Tests that pad a suite without constraining the code:
//!
//!   mirror          an equality whose expected side is the body of the
//!                   function the other side calls, parameters for arguments
//!                   (`expect(total(c)).toBe(c.reduce((s, i) => s + i, 0))`
//!                   beside `total = (xs) => xs.reduce((s, i) => s + i, 0)`):
//!                   it agrees with any bug in that body — medium;
//!   duplicate       a test whose body is another's in the same file once
//!                   literals are masked, most of its statements copied word
//!                   for word: one table-driven test says it once, and a
//!                   reader sees what varies — low. A parametrised test is
//!                   already that table; a body whose literals sit in most of
//!                   its statements is a case named for what it shows;
//!   snapshot-count  more snapshot assertions in a test file than
//!                   `maxSnapshots`: each records what the code printed last
//!                   time, and an update rewrites them all — low, measured;
//!   snapshot-size   snapshots longer than `maxSnapshotLines`, in lines in
//!                   all: nobody reviews a long one when it changes — low,
//!                   measured.
//!
//! The snapshot rules are measured: a file already over grows and fails
//! again. A mirror is read only where both sides are expressions: Rust's
//! `assert_eq!` holds a token tree, and is not read. Snapshot files beside the
//! tests (`__snapshots__/*.snap`) are counted through the assertions that
//! write them, not read.
use std::collections::{BTreeSet, HashMap};

use serde_json::{Map, Value};
use tree_sitter::Node;

use super::context::{Ctx, SourceFile};
use super::fields::integer;
use super::finding::{Finding, Severity};
use super::size::{Setting, limit, line_of, validate_settings};
use super::{Check, Output};
use crate::lang::functions::{Function, functions_of};
use crate::lang::shape::{Token, argued_shape, call_of, is_literal, returned_shape, same, statements, tokens};
use crate::lang::testing::{Testing, tests_of};
use crate::lang::{captures, text_of};

pub struct TestMirror;

const ID: &str = "test-mirror";
const MAX_SNAPSHOTS: (&str, u64) = ("maxSnapshots", 20);
/// eslint-plugin-jest's `no-large-snapshots` default.
const MAX_SNAPSHOT_LINES: (&str, u64) = ("maxSnapshotLines", 50);
/// `expect(slug("a")).toBe("b")` has five: `expect`, `slug`, two literals, `toBe`.
const MIN_TOKENS: (&str, u64) = ("minDuplicateTokens", 4);
/// Shorter than `a + b` is a name or a value, not a rule to restate.
const MIN_MIRROR_TOKENS: usize = 3;

impl Check for TestMirror {
    fn id(&self) -> &'static str {
        ID
    }
    fn title(&self) -> &'static str {
        "Tests constrain the code"
    }
    fn description(&self) -> &'static str {
        "Expected values computed by the code's own expression, test bodies that differ only in literals, and snapshot spam."
    }
    fn reads(&self) -> super::Reads {
        super::Reads::Code(&[super::Need::TESTING])
    }
    fn per_file(&self) -> bool {
        // A mirror is found in the function's own file, not the test's.
        false
    }
    fn validate(&self, settings: &Map<String, Value>) -> Result<(), String> {
        let known = [MAX_SNAPSHOTS, MAX_SNAPSHOT_LINES, MIN_TOKENS].map(|(name, _)| (name, Setting::Limit));
        validate_settings(settings, &known)
    }
    fn settings(&self) -> Value {
        let describe = |(name, default): (&'static str, u64), what: &str| {
            (name, integer(1, &format!("{what} (default {default}).")))
        };
        let fields = [
            describe(MAX_SNAPSHOTS, "Snapshot assertions a test file may have"),
            describe(MAX_SNAPSHOT_LINES, "Lines a snapshot assertion may span"),
            describe(MIN_TOKENS, "Names and literals a test body needs before it is compared with the others"),
        ];
        Value::Object(fields.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
    }
    fn run(&self, ctx: &Ctx, settings: &Map<String, Value>) -> Vec<Output> {
        let tests: Vec<(&SourceFile, &Testing)> =
            ctx.files.iter().filter(|f| f.is_test).filter_map(|f| Some((f, f.pack.caps.testing?))).collect();
        let min_tokens = usize::try_from(limit(settings, MIN_TOKENS)).unwrap_or(usize::MAX);
        let mut out = mirrors(ctx.files, &tests);
        for (file, cap) in &tests {
            out.extend(duplicates(file, min_tokens));
            out.extend(snapshots(file, cap, limit(settings, MAX_SNAPSHOTS), limit(settings, MAX_SNAPSHOT_LINES)));
        }
        out.into_iter().map(Output::Finding).collect()
    }
}

/// One side of an equality that calls a function, and the other side.
struct Side<'t, 's> {
    assert: Node<'t>,
    callee: &'s str,
    args: Vec<Node<'t>>,
    expected: Node<'t>,
}

fn sides<'t, 's>(file: &'s SourceFile, tree: &'t tree_sitter::Tree, cap: &Testing) -> Vec<Side<'t, 's>> {
    let mut out = Vec::new();
    for m in captures(file.pack, &file.rel, tree, &file.text, cap.equality) {
        let (Some(assert), Some(left), Some(right)) = (m.get("assert"), m.get("left"), m.get("right")) else {
            continue;
        };
        for (actual, expected) in [(left, right), (right, left)] {
            if let Some((callee, args)) = call_of(actual, &file.text).filter(|(c, _)| !c.is_empty()) {
                out.push(Side { assert, callee, args, expected });
            }
        }
    }
    out
}

/// The functions outside the tests a test calls, by their last name.
type Definitions<'s> = HashMap<String, Vec<(&'s SourceFile, Function)>>;

fn mirrors(files: &[SourceFile], tests: &[(&SourceFile, &Testing)]) -> Vec<Finding> {
    let parsed: Vec<_> = tests.iter().filter_map(|(f, cap)| Some((*f, f.parsed().tree.as_ref()?, *cap))).collect();
    let found: Vec<_> = parsed.iter().map(|(f, tree, cap)| (*f, sides(f, tree, cap))).collect();
    let names: BTreeSet<&str> = found.iter().flat_map(|(_, s)| s.iter().map(|s| s.callee)).collect();
    if names.is_empty() {
        return Vec::new();
    }
    let definitions = definitions(files, &names);
    let mut out = Vec::new();
    for (file, sides) in &found {
        for side in sides {
            let Some(defs) = definitions.get(side.callee) else { continue };
            if let Some(shape) = defs.iter().find_map(|(def, function)| mirrored(file, side, def, function)) {
                let shown: String = shape.chars().take(60).collect();
                let message = format!(
                    "the expected side restates {}()'s own body ({shown}) — it agrees with whatever that body gets wrong",
                    side.callee
                );
                let line = line_of(side.assert.start_position().row);
                out.push(Finding::new(ID, "mirror", Severity::Medium, &file.rel, line, side.callee, &message));
            }
        }
    }
    out
}

fn definitions<'s>(files: &'s [SourceFile], names: &BTreeSet<&str>) -> Definitions<'s> {
    let mut out: Definitions = HashMap::new();
    for file in files.iter().filter(|f| !f.is_test && names.iter().any(|n| f.text.contains(n))) {
        let Some(tree) = &file.parsed().tree else { continue };
        for f in functions_of(file.pack, tree, &file.text) {
            let last = f.name.rsplit(['.', ':']).next().unwrap_or(&f.name);
            if names.contains(last) {
                out.entry(last.to_owned()).or_default().push((file, f.clone()));
            }
        }
    }
    out
}

/// The body's text, when the side's expected value is what `function`
/// returns with the call's arguments in its parameters' places.
fn mirrored(test: &SourceFile, side: &Side, def: &SourceFile, function: &Function) -> Option<String> {
    let tree = def.parsed().tree.as_ref()?;
    let (body, node) = returned_shape(tree, function, &def.text, &def.parsed().comments, side.args.len())?;
    // A literal with the parameters in it (`` `reg-${run}.example` ``) is how
    // the expected value of a formatter is written: it computes nothing to copy.
    if body.len() < MIN_MIRROR_TOKENS || is_literal(node.kind()) {
        return None;
    }
    let expected = argued_shape(side.expected, &side.args, &test.text, &test.parsed().comments);
    same(&body, &expected).then(|| text_of(&node, &def.text).split_whitespace().collect::<Vec<_>>().join(" "))
}

/// A test already seen with a body's shape: its name and its statements.
type Seen<'a> = (String, Vec<Vec<Token<'a>>>);

fn duplicates(file: &SourceFile, min_tokens: usize) -> Vec<Finding> {
    let Some(tree) = &file.parsed().tree else { return Vec::new() };
    let comments = &file.parsed().comments;
    let mut seen: HashMap<Vec<Token>, Vec<Seen<'_>>> = HashMap::new();
    let mut out = Vec::new();
    // A parametrised test is already the table the finding asks for.
    for test in tests_of(file.pack, tree, &file.text).into_iter().filter(|t| !t.table) {
        let Some(body) = test.body else { continue };
        let shape = tokens(body, &file.text, comments, &|_| 0, true);
        if shape.iter().filter(|t| t.is_word()).count() < min_tokens {
            continue;
        }
        let name = test.name.unwrap_or_else(|| "<unnamed>".to_owned());
        let verbatim: Vec<Vec<Token>> =
            statements(body, comments).into_iter().map(|s| tokens(s, &file.text, comments, &|_| 0, false)).collect();
        let earlier = seen.entry(shape).or_default();
        if let Some((first, copied)) = earlier.iter().find_map(|(n, s)| Some((n, copied(s, &verbatim)?))) {
            let message = format!(
                "\"{name}\" is \"{first}\" with other literals, {copied} of its {} statements copied word for word — one table-driven test says them once, and shows what varies",
                verbatim.len()
            );
            let line = line_of(test.node.start_position().row);
            out.push(Finding::new(ID, "duplicate", Severity::Low, &file.rel, line, &name, &message));
        } else {
            earlier.push((name, verbatim));
        }
    }
    out
}

/// How many statements two bodies of one shape share word for word, when
/// they are most of them. A statement where a literal differs is
/// what its test is about; where most do, each test is a case named for what
/// it shows (`assert slug("A b") == "a-b"`), and a table would only move the
/// literals away from their names. The copied setup around them is what one
/// table says once.
fn copied(a: &[Vec<Token>], b: &[Vec<Token>]) -> Option<usize> {
    let shared = a.iter().zip(b).filter(|(x, y)| x == y).count();
    (a.len() == b.len() && shared.saturating_mul(2) > a.len()).then_some(shared)
}

fn snapshots(file: &SourceFile, cap: &Testing, max_count: u64, max_lines: u64) -> Vec<Finding> {
    let Some(tree) = &file.parsed().tree else { return Vec::new() };
    let mut nodes: Vec<Node> = captures(file.pack, &file.rel, tree, &file.text, cap.snapshots)
        .iter()
        .filter_map(|m| m.get("snapshot"))
        .collect();
    nodes.sort_by_key(Node::id);
    nodes.dedup_by_key(|n| n.id());
    let lines = |n: &Node| {
        u64::try_from(n.end_position().row.saturating_sub(n.start_position().row))
            .map_or(u64::MAX, |r| r.saturating_add(1))
    };
    let count = u64::try_from(nodes.len()).unwrap_or(u64::MAX);
    let long: Vec<u64> = nodes.iter().map(lines).filter(|&l| l > max_lines).collect();
    let long_lines = long.iter().fold(0u64, |a, &l| a.saturating_add(l));
    let mut out = Vec::new();
    if count > max_count {
        let message = format!(
            "{count} snapshot assertions (limit {max_count}) — each records what the code printed last time, and one update rewrites them all"
        );
        out.push(measured(Finding::new(ID, "snapshot-count", Severity::Low, &file.rel, 0, "file", &message), count));
    }
    if long_lines > 0 {
        let message = format!(
            "{} snapshots over {max_lines} lines, {long_lines} lines in all — a long snapshot is accepted when it changes, not read",
            long.len()
        );
        out.push(measured(
            Finding::new(ID, "snapshot-size", Severity::Low, &file.rel, 0, "file", &message),
            long_lines,
        ));
    }
    out
}

fn measured(mut finding: Finding, measure: u64) -> Finding {
    finding.measure = Some(measure);
    finding
}

#[cfg(test)]
mod tests;
