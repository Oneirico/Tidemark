//! `test-tautology` (#41). Tests that pass whatever the code does:
//!
//!   self-equal     the same expression on both sides of an equality
//!                  (`assert.equal(total, total)`) — low. Not one that
//!                  calls: `f(x) == f(x)` evaluates twice, and is how a
//!                  determinism test is written (#115);
//!   constant-echo  a CONSTANT asserted equal to a literal
//!                  (`assert.equal(MAX_COMPARE, 4)`): a second copy of the
//!                  value, checked against the first; nothing reads it — low.
//!                  Not a member of a name the file assigns: `out.TMPDIR`,
//!                  after `const out = judgeEnv(…)`, is what the code made of
//!                  its input (#115);
//!   always-true    a condition that holds whatever the code does
//!                  (`assert x == 2 or True`, `assert len(x) >= 0`), in
//!                  Python (#168) — low;
//!   self-golden    a test that writes its golden fixture when the fixture is
//!                  missing, then compares the code with what the code just
//!                  wrote — medium: delete the fixture and the test passes.
//!
//! An expected value computed by the code's own rule is the same defect in
//! general, and needs a reader to see it (ADR-0002 §2.1).
use std::sync::LazyLock;

use regex::Regex;

use super::context::{Ctx, SourceFile};
use super::finding::{Finding, Severity};
use super::{Check, Output};
use crate::lang::testing::{Testing, guarded_write};
use crate::lang::{captures, text_of};

pub struct TestTautology;

const ID: &str = "test-tautology";

/// `MAX`, `mod.MAX` — not `row.totals.USD`, which is data.
static CONSTANT: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"^(?:[\w$]+\.)?[A-Z][A-Z0-9_]{2,}$").ok());
/// Evaluates something: a call, a construction, an await, a macro.
static EVALUATES: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"[\w$)\]!]\s*\(|\b(?:new|await)\b|^@|\s@").ok());
static LITERAL: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r#"^(?:-?[\d_]+(?:\.[\d_]+)?|"(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*'|`(?:[^`\\]|\\.)*`|true|false|True|False)$"#,
    )
    .ok()
});

impl Check for TestTautology {
    fn id(&self) -> &'static str {
        ID
    }
    fn title(&self) -> &'static str {
        "Tests can fail"
    }
    fn description(&self) -> &'static str {
        "Assertions of an expression against itself, of a constant against its own literal, of a condition that is always true, and golden fixtures a test regenerates when missing."
    }
    fn reads(&self) -> super::Reads {
        super::Reads::Code(&[super::Need::TESTING])
    }
    fn per_file(&self) -> bool {
        true
    }
    fn by_chunk(&self) -> bool {
        true
    }
    fn validate(&self, settings: &serde_json::Map<String, serde_json::Value>) -> Result<(), String> {
        match settings.keys().next() {
            Some(key) => Err(format!("{key}: unknown setting")),
            None => Ok(()),
        }
    }
    fn settings(&self) -> serde_json::Value {
        serde_json::json!({})
    }
    fn run(&self, ctx: &Ctx, _settings: &serde_json::Map<String, serde_json::Value>) -> Vec<Output> {
        let mut out = Vec::new();
        for file in ctx.files.iter().filter(|f| f.is_test) {
            let Some(cap) = file.pack.caps.testing else { continue };
            let found = equalities(file, cap).into_iter().chain(conditions(file, cap)).chain(goldens(file, cap));
            out.extend(found.map(Output::Finding));
        }
        out
    }
}

fn line_of(node: &tree_sitter::Node) -> u32 {
    u32::try_from(node.start_position().row.saturating_add(1)).unwrap_or(u32::MAX)
}

fn equalities(file: &SourceFile, cap: &Testing) -> Vec<Finding> {
    let Some(tree) = &file.parsed().tree else { return Vec::new() };
    let mut out = Vec::new();
    for m in captures(file.pack, &file.rel, tree, &file.text, cap.equality) {
        let (Some(assert), Some(left), Some(right)) = (m.get("assert"), m.get("left"), m.get("right")) else {
            continue;
        };
        let side = |n| text_of(&n, &file.text).trim();
        let assigned = |name: &str| assigns(file, name);
        if let Some((rule, key, message)) = tautology(side(left), side(right), &assigned) {
            out.push(Finding::new(ID, rule, Severity::Low, &file.rel, line_of(&assert), &key, &message));
        }
    }
    out
}

fn norm(s: &str) -> String {
    s.split_whitespace().collect()
}

/// Whether the file's code binds `name` by assignment, other than to an
/// import (`const cfg = require("./cfg")` is a module): a value it computed.
fn assigns(file: &SourceFile, name: &str) -> bool {
    let Ok(binding) = Regex::new(&format!(r"(?:^|[^\w$.])(?:{})\s*(?::[^=]*)?=([^=>].*)?$", regex::escape(name)))
    else {
        return false;
    };
    file.code().iter().filter_map(|line| binding.captures(line)).any(|c| {
        let value = c.get(1).map_or("", |v| v.as_str()).trim_start();
        !(value.starts_with("require(") || value.starts_with("import(") || value.starts_with("await import("))
    })
}

/// What an equality's two sides say when it cannot fail: (rule, key, message).
/// `assigned` says whether the file assigns a name.
fn tautology(a: &str, b: &str, assigned: &dyn Fn(&str) -> bool) -> Option<(&'static str, String, String)> {
    let evaluates = |s: &str| EVALUATES.as_ref().is_none_or(|r| r.is_match(s));
    if !a.is_empty() && norm(a) == norm(b) && !evaluates(a) {
        let shown: String = a.chars().take(60).collect();
        return Some(("self-equal", norm(a), format!("{shown} is asserted equal to itself — it cannot fail")));
    }
    let (constant, literal) = (CONSTANT.as_ref()?, LITERAL.as_ref()?);
    let (name, value) = if constant.is_match(a) && literal.is_match(b) {
        (a, b)
    } else if constant.is_match(b) && literal.is_match(a) {
        (b, a)
    } else {
        return None;
    };
    if name.split_once('.').is_some_and(|(holder, _)| assigned(holder)) {
        return None;
    }
    let shown: String = value.chars().take(40).collect();
    let message = format!(
        "{name} is asserted equal to its own value, {shown} — a second copy, not a check of anything that reads it"
    );
    Some(("constant-echo", name.to_owned(), message))
}

fn conditions(file: &SourceFile, cap: &Testing) -> Vec<Finding> {
    let (Some(tree), Some(always)) = (&file.parsed().tree, cap.hollow.and_then(|h| h.always)) else {
        return Vec::new();
    };
    let builtin = captures(file.pack, &file.rel, tree, &file.text, always.rebinds).is_empty();
    let mut out = Vec::new();
    for m in captures(file.pack, &file.rel, tree, &file.text, always.conditions) {
        let (Some(assert), Some(condition)) = (m.get("assert"), m.get("condition")) else { continue };
        let Some(condition) = (always.holds)(condition, &file.text, builtin) else { continue };
        let key = norm(text_of(&condition, &file.text));
        let shown: String = text_of(&condition, &file.text).chars().take(60).collect();
        let message = format!("`{shown}` is always true — the assertion cannot fail");
        out.push(Finding::new(ID, "always-true", Severity::Low, &file.rel, line_of(&assert), &key, &message));
    }
    out
}

fn goldens(file: &SourceFile, cap: &Testing) -> Vec<Finding> {
    let Some(tree) = &file.parsed().tree else { return Vec::new() };
    let writes: Vec<_> = captures(file.pack, &file.rel, tree, &file.text, cap.golden.write)
        .iter()
        .filter_map(|m| m.get("write"))
        .collect();
    let mut out = Vec::new();
    for m in captures(file.pack, &file.rel, tree, &file.text, cap.golden.missing) {
        let Some(path) = m.get("path") else { continue };
        if !writes.iter().any(|w| guarded_write(&path, w)) {
            continue;
        }
        let key = norm(text_of(&path, &file.text));
        let message = format!(
            "the expected file {key} is written by the test when it is missing — delete it and the test passes against whatever the code does"
        );
        out.push(Finding::new(ID, "self-golden", Severity::Medium, &file.rel, line_of(&path), &key, &message));
    }
    out
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_always;
