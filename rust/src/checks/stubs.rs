//! `stubs` (#16): scaffolding left in runtime code. Generated code says
//! "later" a lot: a TODO where the auth check should be, a function that
//! raises NotImplementedError, a body that is only `pass`. Each is a decision
//! deferred into production.
//!
//!   marker           TODO / FIXME / XXX / HACK opening a comment line: low,
//!                    medium when it names auth, security, validation, a
//!                    secret or a permission; every language;
//!   not-implemented  what the pack's `health` says "not implemented" is:
//!                    medium; inside an abstract method it is the contract;
//!   empty-body       a function whose whole body does nothing, where the pack
//!                    says what that is (Python's `pass`): low;
//!   placeholder      "lorem ipsum" in code, not a comment, a line break in it
//!                    or not: low.
//!
//! A marker is judged by its own line. Reading its sentence on (#162) raised 5
//! of 1,304 on public repositories to medium, and all 5 wrongly.
//!
//! Runtime code only: tests and fixtures stub on purpose.
use serde_json::{Map, Value};
use tree_sitter::{Node, Tree};

use super::context::{Ctx, SourceFile};
use super::finding::{Finding, Severity};
use super::size::line_of;
use super::{Check, Output};
use crate::lang::functions::Functions;
use crate::lang::health::Stubs as StubsCap;
use crate::lang::{captures, text_of};

pub struct Stubs;

impl Check for Stubs {
    fn id(&self) -> &'static str {
        "stubs"
    }
    fn title(&self) -> &'static str {
        "No scaffolding left in runtime code"
    }
    fn description(&self) -> &'static str {
        "TODO/FIXME markers, not-implemented raises, empty Python bodies and placeholder text in runtime code."
    }
    fn reads(&self) -> super::Reads {
        super::Reads::Code(&[super::Need::HEALTH])
    }
    fn per_file(&self) -> bool {
        true
    }
    fn by_chunk(&self) -> bool {
        true
    }
    fn validate(&self, settings: &Map<String, Value>) -> Result<(), String> {
        match settings.keys().next() {
            Some(key) => Err(format!("{key}: unknown setting")),
            None => Ok(()),
        }
    }
    fn settings(&self) -> serde_json::Value {
        serde_json::json!({})
    }
    fn run(&self, ctx: &Ctx, _settings: &Map<String, Value>) -> Vec<Output> {
        let mut out = Vec::new();
        for file in ctx.files.iter().filter(|f| !f.is_test) {
            out.extend(markers(file));
            out.extend(placeholders(file));
            let tree = file.parsed().tree.as_ref();
            if let (Some(tree), Some(health)) = (tree, file.pack.caps.health) {
                let functions = file.pack.caps.functions;
                out.extend(not_implemented(file, tree, &health.stubs, functions));
                out.extend(functions.map(|f| empty_bodies(file, tree, &health.stubs, f)).unwrap_or_default());
            }
        }
        out.into_iter().map(Output::Finding).collect()
    }
}

const MARKERS: [&str; 4] = ["TODO", "FIXME", "XXX", "HACK"];
/// What opens a comment line before its first word: `//`, `#`, `/*`, a block
/// comment's ` * `, Julia's `#=`.
const OPENERS: &[char] = &['/', '*', '#', '=', '-', '!'];
/// Words that make a deferred decision a security one, by how they begin.
const SENSITIVE: [&str; 10] =
    ["auth", "secur", "validat", "sanitis", "sanitiz", "secret", "password", "token", "permission", "inject"];

/// A marker is the first word of its comment line: prose that mentions one,
/// or quotes one, is not a marker.
fn marker(line: &str) -> Option<(&'static str, String)> {
    let body = line.trim_start().trim_start_matches(OPENERS).trim_start();
    let word = MARKERS.iter().copied().find(|m| body.starts_with(m))?;
    let rest = body.get(word.len()..).unwrap_or_default();
    if rest.chars().next().is_some_and(|c| c.is_alphanumeric() || c == '_') {
        return None;
    }
    let rest = rest.strip_prefix([':', '(']).unwrap_or(rest);
    let closed =
        ["*/", "=#", "\"\"\"", "'''"].iter().fold(rest.trim(), |r, close| r.trim_end_matches(close).trim_end());
    Some((word, closed.to_owned()))
}

fn sensitive(text: &str) -> bool {
    text.split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .map(str::to_lowercase)
        .any(|w| w == "csrf" || w == "xss" || SENSITIVE.iter().any(|s| w.starts_with(s)))
}

fn clip(text: &str, n: usize) -> String {
    text.chars().take(n).collect()
}

fn markers(file: &SourceFile) -> Vec<Finding> {
    let mut out = Vec::new();
    for comment in &file.parsed().comments {
        let text = file.text.get(comment.start_byte..comment.end_byte).unwrap_or_default();
        for (i, line) in text.split('\n').enumerate() {
            let Some((word, rest)) = marker(line) else { continue };
            let security = sensitive(&rest);
            let severity = if security { Severity::Medium } else { Severity::Low };
            let key = format!("{word}|{}", clip(&rest, 60));
            let on = if security { " on a security-relevant line" } else { "" };
            let message = format!("{word}{on}: {}", clip(&rest, 100));
            let line = line_of(comment.start_line.saturating_add(i));
            out.push(Finding::new("stubs", "marker", severity, &file.rel, line, &key, &message));
        }
    }
    out
}

/// "lorem ipsum" left in a string or markup: comments are blanked from the
/// code view, so what is left is something a user would see.
fn placeholders(file: &SourceFile) -> Vec<Finding> {
    let code = file.code();
    let placeholder = |row: usize, l: &str| {
        let l = l.to_ascii_lowercase();
        let wrapped = l.trim_end().ends_with("lorem") && code.get(row + 1).is_some_and(|next| goes_on(&l, next));
        wrapped
            || l.match_indices("lorem").any(|(i, _)| {
                let after = l.get(i.saturating_add(5)..).unwrap_or_default();
                after.starts_with(char::is_whitespace) && after.trim_start().starts_with("ipsum")
            })
    };
    let message = "placeholder text in runtime code";
    (code.iter().enumerate().filter(|(row, l)| placeholder(*row, l)))
        .map(|(i, _)| {
            Finding::new("stubs", "placeholder", Severity::Low, &file.rel, line_of(i), "lorem-ipsum", message)
        })
        .collect()
}

/// Whether a line that ends with "lorem" goes on as "ipsum …" on the `next`:
/// not a list of words, one a line.
fn goes_on(line: &str, next: &str) -> bool {
    let next = next.trim().to_ascii_lowercase();
    next.starts_with("ipsum") && !(line.trim() == "lorem" && next == "ipsum")
}

/// The function `node` is in, if the pack can say.
fn enclosing<'t>(node: Node<'t>, functions: Option<&Functions>, text: &str) -> Option<Node<'t>> {
    let describe = functions?.describe;
    std::iter::successors(node.parent(), Node::parent).find(|n| describe(*n, text).is_some())
}

fn not_implemented(file: &SourceFile, tree: &Tree, stubs: &StubsCap, functions: Option<&Functions>) -> Vec<Finding> {
    let mut out = Vec::new();
    for found in captures(file.pack, &file.rel, tree, &file.text, stubs.not_implemented) {
        let Some(stub) = found.get("stub") else { continue };
        if enclosing(stub, functions, &file.text).is_some_and(|f| (stubs.is_abstract)(f, &file.text)) {
            continue;
        }
        let key = clip(&text_of(&stub, &file.text).split_whitespace().collect::<Vec<_>>().join(" "), 80);
        let message = "not implemented — a caller reaching this fails at run time, not at review";
        let line = line_of(stub.start_position().row);
        out.push(Finding::new("stubs", "not-implemented", Severity::Medium, &file.rel, line, &key, message));
    }
    out
}

fn empty_bodies(file: &SourceFile, tree: &Tree, stubs: &StubsCap, functions: &Functions) -> Vec<Finding> {
    let mut out = Vec::new();
    let mut cursor = tree.walk();
    let mut stack = vec![tree.root_node()];
    while let Some(node) = stack.pop() {
        stack.extend(node.children(&mut cursor));
        let Some(f) = (functions.describe)(node, &file.text) else { continue };
        let Some(only) = (stubs.empty_body)(node, &file.text) else { continue };
        let message = format!("{}() does nothing (`{only}`) — finish it, or say why it is empty", f.name);
        let line = line_of(f.span.start_line);
        out.push(Finding::new("stubs", "empty-body", Severity::Low, &file.rel, line, &f.name, &message));
    }
    out.sort_by_key(|f| f.line);
    out
}

#[cfg(test)]
mod tests;
