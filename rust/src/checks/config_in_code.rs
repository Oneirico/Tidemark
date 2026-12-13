//! `config-in-code`: endpoints, credentials and environment names written into
//! code, and environment reads that silently fall back to a deploy-specific
//! value. Every value is a string literal's, from the tree: a URL in a comment
//! or a docstring is prose, and `"a" + "b"` is two strings, not one guess.
use std::collections::BTreeSet;

use serde_json::{Map, Value};

use super::context::{Ctx, SourceFile};
use super::finding::Finding;
use super::{Check, Output};
use crate::lang::text::{Text, each_node};
use crate::lang::{captures, text_of};
use tree_sitter::Node;

mod rules;

use rules::{Classifier, Found};

pub struct ConfigInCode;

const ID: &str = "config-in-code";

impl Check for ConfigInCode {
    fn id(&self) -> &'static str {
        ID
    }
    fn title(&self) -> &'static str {
        "Configuration kept out of code"
    }
    fn description(&self) -> &'static str {
        "Endpoints, credentials and environment names written into code, and env reads that silently fall back to a deploy-specific value."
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
        match settings.keys().next() {
            Some(key) => Err(format!("{key}: unknown setting")),
            None => Ok(()),
        }
    }
    fn settings(&self) -> serde_json::Value {
        serde_json::json!({})
    }
    fn run(&self, ctx: &Ctx, _settings: &Map<String, Value>) -> Vec<Output> {
        // `ownDomains` is the repository's, not this check's: the engine reads it.
        let classifier = Classifier::new(ctx.own_domains);
        // A test's fixtures are not the deployed system's configuration.
        ctx.files.iter().filter(|f| !f.is_test).flat_map(|f| scan(f, &classifier)).map(Output::Finding).collect()
    }
}

fn scan(file: &SourceFile, classifier: &Classifier) -> Vec<Finding> {
    let Some(cap) = file.pack.caps.text else { return Vec::new() };
    let parsed = file.parsed();
    let Some(tree) = parsed.tree.as_ref() else { return Vec::new() };
    let text = file.text.as_str();
    // Rust's unit tests share the file they test: their fixtures are skipped
    // here, as the file filter above skips a test file's.
    let in_test = |n: &Node| cap.in_test.is_some_and(|f| f(n, text));
    let mut found: Vec<(usize, Found)> = Vec::new();
    // An env-default reports its fallback; the endpoint in it is not counted twice.
    let mut reported: Vec<(usize, usize)> = Vec::new();
    if let Some(query) = cap.env_defaults {
        for m in captures(file.pack, &file.rel, tree, text, query) {
            let (Some(name), Some(value)) = (m.get("name"), m.get("value")) else { continue };
            if in_test(&name) {
                continue;
            }
            let fallback = literal(cap, &value, text).unwrap_or_else(|| text_of(&value, text));
            if let Some(f) = rules::env_default(text_of(&name, text), fallback) {
                reported.push((value.start_byte(), value.end_byte()));
                found.push((name.start_position().row, f));
            }
        }
    }
    // A docstring is prose: the pack lists it with the comments.
    let prose: BTreeSet<usize> = parsed.comments.iter().map(|c| c.start_byte).collect();
    // A literal a value is compared with tests the value (`host != "localhost"`):
    // it configures nothing. The walk meets a comparison before its sides.
    let mut compared: BTreeSet<usize> = BTreeSet::new();
    each_node(tree, |n| {
        let row = n.start_position().row;
        if let Some((left, right)) = (cap.comparison)(&n, text) {
            compared.extend([left.start_byte(), right.start_byte()]);
        }
        if let Some(value) = literal(cap, &n, text).filter(|_| !prose.contains(&n.start_byte()) && !in_test(&n)) {
            let inside_default = reported.iter().any(|(a, b)| *a <= n.start_byte() && n.end_byte() <= *b);
            let recognised = n.parent().is_some_and(|p| loopback_names(cap, &p, text));
            if !inside_default && !compared.contains(&n.start_byte()) && !recognised {
                found.extend(rules::endpoint(value, classifier).map(|f| (row, f)));
            }
            found.extend(rules::url_credential(value).map(|f| (row, f)));
        }
        if let Some((key, value)) = (cap.assignment)(&n, text) {
            let key = literal(cap, &key, text).unwrap_or_else(|| text_of(&key, text));
            let secret = literal(cap, &value, text).and_then(|v| rules::assigned_secret(key, v));
            found.extend(secret.map(|f| (row, f)));
        }
        if let Some((left, right)) = (cap.comparison)(&n, text) {
            found.extend(
                branch(cap, &left, &right, text).or_else(|| branch(cap, &right, &left, text)).map(|f| (row, f)),
            );
        }
    });
    // Stable: on one line, a default comes before what the walk found.
    found.sort_by_key(|(row, _)| *row);
    found
        .into_iter()
        .map(|(row, f)| {
            let line = u32::try_from(row + 1).unwrap_or(u32::MAX);
            Finding::new(ID, f.rule, f.severity, &file.rel, line, &f.key, &f.message)
        })
        .collect()
}

/// `node` holds only string literals, two or more, each a name of this
/// machine: `new Set(["127.0.0.1", "localhost"])` recognises loopback the way
/// `host === "localhost"` does. One address to connect to is not a set of them.
fn loopback_names(cap: &Text, node: &Node, text: &str) -> bool {
    let mut cursor = node.walk();
    let items: Vec<Node> = node.named_children(&mut cursor).filter(|c| !c.is_extra()).collect();
    items.len() >= 2 && items.iter().all(|c| literal(cap, c, text).is_some_and(rules::is_loopback_name))
}

/// A comparison of `side` with the literal `value`.
fn branch(cap: &Text, side: &Node, value: &Node, text: &str) -> Option<Found> {
    rules::env_name_branch(text_of(side, text), literal(cap, value, text)?)
}

/// The contents of `node` when it is a string literal.
fn literal<'s>(cap: &Text, node: &Node, text: &'s str) -> Option<&'s str> {
    let (from, to) = (cap.literal)(node, text)?;
    text.get(from..to)
}

#[cfg(test)]
mod tests;
