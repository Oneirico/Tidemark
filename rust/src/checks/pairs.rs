//! `pairs` (#6). A repository declares that every name on one side must have
//! its match on the other: each regression catalogue case has an automated
//! test naming it, each table in a migration is in the classification file.
//! A side is a set of names, read from file paths or file text by a pattern;
//! the names are what is paired, not the files.
//!
//!   unpaired  a name on side `a` that side `b` does not have. Keyed by the
//!             rule and the name, so the baseline stops new ones; a name that
//!             is deliberately alone is waived with a reason on its line.
//!
//! The paired count per rule is a floor (`Output::Floor`): it rises freely and
//! may not fall, so deleting a paired item fails until a reviewer accepts it.
//! Off until `rules` is set; nothing here knows any repository's layout.
use std::collections::{BTreeMap, BTreeSet};

use regex::Regex;
use serde_json::{Map, Value};

use super::context::Ctx;
use super::fields::{Object, Problems, nonempty};
use super::finding::{Finding, Severity};
use super::glob::matches_any;
use super::{Check, Output};

#[cfg(test)]
mod tests;
mod within;

pub struct Pairs;

const ID: &str = "pairs";
const CONFIG: &str = ".tidemark/config.json";
const RULE_KEYS: &[&str] = &["name", "a", "b", "because"];
const SIDE_KEYS: &[&str] = &["files", "names", "in", "within"];

/// Where a side's names are read: the file's path, or its text.
#[derive(Clone, Copy, PartialEq, Eq)]
enum From {
    Path,
    Text,
}

struct Side {
    files: Vec<String>,
    names: Regex,
    from: From,
    /// Patterns, each opening a block inside the last: names are read only
    /// from the innermost block's direct children (`within.rs`).
    within: Vec<Regex>,
}

struct Rule {
    name: String,
    a: Side,
    b: Side,
    because: Option<String>,
}

fn side(p: &mut Problems, rule: &Object, key: &str, at: &str) -> Option<Side> {
    let at = format!("{at}.{key}");
    let Some(object) = rule.get(key).and_then(Value::as_object) else {
        p.add(&at, "is required, an object with `files` and `names`");
        return None;
    };
    p.unknown(object, SIDE_KEYS, &at);
    let files = p.required(object, "files", &at);
    let names = match p.string(object, "names", &at) {
        Some(source) => p.regex(&source, &format!("{at}.names")),
        None => {
            p.add(&format!("{at}.names"), "is required");
            None
        }
    };
    let from = match p.one_of(object, "in", &["path", "text"], &at).as_deref() {
        Some("path") => From::Path,
        _ => From::Text,
    };
    let within = within(p, object, from, &at);
    Some(Side { files, names: names?, from, within })
}

fn within(p: &mut Problems, side: &Object, from: From, at: &str) -> Vec<Regex> {
    let Some(sources) = p.strings(side, "within", at) else {
        return Vec::new();
    };
    let at = format!("{at}.within");
    if sources.is_empty() {
        p.add(&at, "must not be empty: leave it out to read every line");
    }
    if from == From::Path {
        p.add(&at, "reads a file's text, so it needs `in` to be `text`");
    }
    sources.iter().enumerate().filter_map(|(i, s)| p.regex(s, &format!("{at}[{i}]"))).collect()
}

fn rules(settings: &Object) -> Result<Vec<Rule>, String> {
    let mut p = Problems::default();
    p.unknown(settings, &["rules"], "");
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for (at, rule) in p.rules(settings) {
        p.unknown(rule, RULE_KEYS, &at);
        let name = p.string(rule, "name", &at);
        if name.is_none() {
            p.add(&format!("{at}.name"), "is required: it names the rule in every finding's key");
        }
        if let Some(n) = &name
            && !seen.insert(n.clone())
        {
            p.add(&format!("{at}.name"), "names another rule too");
        }
        let (a, b) = (side(&mut p, rule, "a", &at), side(&mut p, rule, "b", &at));
        let because = p.string(rule, "because", &at);
        if let (Some(name), Some(a), Some(b)) = (name, a, b) {
            out.push(Rule { name, a, b, because });
        }
    }
    p.into_result(out)
}

fn side_schema(what: &str) -> Value {
    serde_json::json!({
        "type": "object",
        "required": ["files", "names"],
        "properties": {
            "files": nonempty(&format!("Globs: the files {what}'s names are read from.")),
            "names": { "type": "string", "description": "A pattern; each match is a name (its first group if it has one)." },
            "in": { "enum": ["path", "text"], "description": "Read names from each file's path or its text (default text)." },
            "within": nonempty("Patterns, each opening a block (the lines indented under the line it matches) inside the last: names are read only from the innermost block's direct children, such as a YAML mapping's keys or a dict literal's entries."),
        },
        "dependentSchemas": { "within": { "properties": { "in": { "const": "text" } } } },
        "additionalProperties": false,
    })
}

impl Check for Pairs {
    fn id(&self) -> &'static str {
        ID
    }
    fn title(&self) -> &'static str {
        "What must come in pairs does"
    }
    fn description(&self) -> &'static str {
        "A name on one side of a declared pair (a catalogue case, a migration's table) that the other side (its test, its classification) does not have."
    }
    fn reads(&self) -> super::Reads {
        super::Reads::NoSource
    }
    fn per_file(&self) -> bool {
        false
    }
    fn validate(&self, settings: &Map<String, Value>) -> Result<(), String> {
        rules(settings).map(|_| ())
    }
    fn settings(&self) -> Value {
        serde_json::json!({
            "rules": {
                "type": "array",
                "items": {
                    "type": "object",
                    "required": ["name", "a", "b"],
                    "properties": {
                        "name": { "type": "string", "description": "The rule's name; it is part of every finding's key." },
                        "a": side_schema("the side that must be paired"),
                        "b": side_schema("the side that pairs it"),
                        "because": { "type": "string" },
                    },
                    "additionalProperties": false,
                },
            },
        })
    }
    fn run(&self, ctx: &Ctx, settings: &Map<String, Value>) -> Vec<Output> {
        rules(settings).unwrap_or_default().iter().flat_map(|rule| judge(ctx, rule)).collect()
    }
}

/// Each name a side has, with the file and 1-based line that first names it.
fn names(ctx: &Ctx, side: &Side) -> BTreeMap<String, (String, u32)> {
    let found = match side.from {
        From::Path => in_paths(ctx, side),
        From::Text => in_text(ctx, side),
    };
    let mut out: BTreeMap<String, (String, u32)> = BTreeMap::new();
    for (name, rel, line) in found {
        out.entry(name).or_insert((rel, line));
    }
    out
}

/// `(name, file, line)` for each name in a matching file's path, on line 1.
fn in_paths(ctx: &Ctx, side: &Side) -> Vec<(String, String, u32)> {
    let files = ctx.tree.iter().filter(|rel| matches_any(rel, &side.files));
    files.flat_map(|rel| side.names.captures_iter(rel).map(move |c| (name_of(&c).to_owned(), rel.clone(), 1))).collect()
}

/// `(name, file, line)` for each name in a matching file's text, on its line.
fn in_text(ctx: &Ctx, side: &Side) -> Vec<(String, String, u32)> {
    let mut out = Vec::new();
    for (rel, text) in ctx.read_tree(&side.files) {
        for (n, line) in within::lines(&text, &side.within) {
            out.extend(side.names.captures_iter(line).map(|c| (name_of(&c).to_owned(), rel.clone(), n)));
        }
    }
    out
}

/// A match's first group if the pattern has one, else the whole match.
fn name_of<'t>(c: &regex::Captures<'t>) -> &'t str {
    c.get(1).or_else(|| c.get(0)).map_or("", |m| m.as_str())
}

fn judge(ctx: &Ctx, rule: &Rule) -> Vec<Output> {
    let (a, b) = (names(ctx, &rule.a), names(ctx, &rule.b));
    let because = rule.because.as_ref().map(|w| format!(" ({w})")).unwrap_or_default();
    let mut out = Vec::new();
    let mut paired = 0u64;
    for (name, (file, line)) in &a {
        if b.contains_key(name) {
            paired += 1;
            continue;
        }
        let message = format!(
            "`{name}` has no pair under {}{because}: add it, or waive it here with a reason (`tidemark: allow {ID} <why>`).",
            rule.b.files.join(", ")
        );
        let key = format!("{}|{name}", rule.name);
        out.push(Output::Finding(Finding::new(ID, "unpaired", Severity::Medium, file, *line, &key, &message)));
    }
    out.push(Output::Floor { file: CONFIG.to_owned(), key: format!("{}: paired", rule.name), value: paired });
    out
}
