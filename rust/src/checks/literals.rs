//! `literals` (#11): one rule's wording or payload written out by hand in
//! many files — an error message, a refusal object of empty lists and a code.
//! When the rule changes, one copy is updated and the others drift. `calls`
//! cannot see it: it blanks strings on purpose, so a pattern never matches
//! inside one. The cure is to name it once: a constant, an error type or a
//! builder.
//!
//! A string of at least `minWords` words, or an object of at least
//! `minEntries` entries made only of literals, written in at least `minFiles`
//! files. The pack says what is a value (`literals`): a docstring, an
//! interpolated string, a log call's or a format's message, an import path, a
//! type or a key is not. Compared normalised (see `normal`), so quote style,
//! spacing and key order do not hide a copy. Test files are not read: a
//! fixture repeats on purpose. A vocabulary meant to be literal is `allow`ed
//! with the reason.
//!
//! One finding per copy, keyed by the literal, never its place: a file's
//! count of one literal may only fall, a new copy is new, and a literal kept
//! in fewer than `minFiles` files is no finding at all.
//!
//! Report-only (ADR-0001 §5: a literal repeated across files is sometimes a
//! vocabulary, not a rule, and a line scanner cannot tell which): shown and
//! baselined, never gating, unless the repository sets a `ceiling` and holds
//! more copies than that.
use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value as Json};

use super::context::Ctx;
use super::fields::{Object, Problems, integer};
use super::finding::{Finding, Severity};
use super::{Check, Output};
use crate::lang::literals::Value as LiteralValue;

mod normal;

use normal::{Normal, normalise, words};

pub struct Literals;

const ID: &str = "literals";
const KEYS: &[&str] = &["literal", "because"];
const SETTINGS: &[&str] = &["minWords", "minEntries", "minFiles", "allow", "ceiling"];

/// The defaults, measured on pilots: strings of two words there were mostly
/// vocabularies (statuses, column names, SQL keywords), not rules, and
/// objects of one entry mostly a call's options.
const MIN_WORDS: u64 = 3;
const MIN_ENTRIES: u64 = 2;
const MIN_FILES: u64 = 3;

/// Each literal by its key: the literal, and every copy's file and 0-based row.
type Copies<'a> = BTreeMap<String, (Normal, Vec<(&'a str, usize)>)>;

struct Settings {
    min_words: usize,
    min_entries: usize,
    min_files: usize,
    /// Each allowed literal, normalised as a string is.
    allow: BTreeSet<String>,
    ceiling: Option<u64>,
}

fn read(settings: &Map<String, Json>) -> Result<Settings, String> {
    let mut p = Problems::default();
    p.unknown(settings, SETTINGS, "");
    let mut count = |key: &str, default: u64, minimum: u64| match settings.get(key) {
        None => default,
        Some(v) => match v.as_u64().filter(|n| *n >= minimum) {
            Some(n) => n,
            None => {
                p.add(key, &format!("must be an integer of at least {minimum}"));
                default
            }
        },
    };
    let as_usize = |n: u64| usize::try_from(n).unwrap_or(usize::MAX);
    let min_words = as_usize(count("minWords", MIN_WORDS, 1));
    let min_entries = as_usize(count("minEntries", MIN_ENTRIES, 1));
    let min_files = as_usize(count("minFiles", MIN_FILES, 2));
    let ceiling = settings.get("ceiling").map(|_| count("ceiling", 0, 0));
    let mut allow = BTreeSet::new();
    for (at, object) in p.objects(settings, "allow") {
        allow.extend(allowed(&mut p, object, &at));
    }
    p.into_result(Settings { min_words, min_entries, min_files, allow, ceiling })
}

/// An entry with a literal and a reason; an allowance without its reason is
/// a waiver nobody can review.
fn allowed(p: &mut Problems, object: &Object, at: &str) -> Option<String> {
    p.unknown(object, KEYS, at);
    let literal = p.present(object, "literal", at);
    p.present(object, "because", at)?;
    Some(words(&literal?).join(" "))
}

impl Check for Literals {
    fn id(&self) -> &'static str {
        ID
    }
    fn title(&self) -> &'static str {
        "A rule's literal is written once"
    }
    fn description(&self) -> &'static str {
        "Strings, and objects of literals, written by hand in many files — an error message, a refusal payload: name each once."
    }
    fn per_file(&self) -> bool {
        false
    }
    fn validate(&self, settings: &Map<String, Json>) -> Result<(), String> {
        read(settings).map(|_| ())
    }
    fn settings(&self) -> Json {
        serde_json::json!({
            "minWords": with_default(integer(1, "The fewest words a string has to be counted."), MIN_WORDS),
            "minEntries": with_default(integer(1, "The fewest entries an object of literals has to be counted."), MIN_ENTRIES),
            "minFiles": with_default(integer(2, "The fewest files a literal is written in to be reported."), MIN_FILES),
            "allow": {
                "type": "array",
                "description": "Literals meant to be written as literals (a vocabulary, an enum's spelling), each with the reason.",
                "items": {
                    "type": "object",
                    "properties": {
                        "literal": { "type": "string", "minLength": 1, "description": "A string's text, or the finding's key." },
                        "because": { "type": "string", "minLength": 1, "description": "Why it is written in many places." },
                    },
                    "required": ["literal", "because"],
                    "additionalProperties": false,
                },
            },
            "ceiling": integer(0, "How many copies the repository may hold and the check only report; above it, a new one gates (default: none, report-only)."),
        })
    }
    fn run(&self, ctx: &Ctx, settings: &Map<String, Json>) -> Vec<Output> {
        let Ok(s) = read(settings) else { return Vec::new() };
        let mut out = Vec::new();
        for (n, at) in copies(ctx, &s).values() {
            let files: BTreeSet<&str> = at.iter().map(|(rel, _)| *rel).collect();
            if files.len() >= s.min_files {
                out.extend(at.iter().map(|(rel, row)| finding(n, &files, rel, *row)));
            }
        }
        let gates = s.ceiling.is_some_and(|c| u64::try_from(out.len()).unwrap_or(u64::MAX) > c);
        out.into_iter()
            .map(|mut f| {
                f.advisory = !gates;
                Output::Finding(f)
            })
            .collect()
    }
}

/// Every literal counted in a runtime file, with each of its copies.
fn copies<'a>(ctx: &'a Ctx, s: &Settings) -> Copies<'a> {
    let mut seen: Copies = BTreeMap::new();
    for file in ctx.files.iter().filter(|f| !f.is_test) {
        let Some(cap) = file.pack.caps.literals else { continue };
        let Some(tree) = file.parsed().tree.as_ref() else { continue };
        for found in (cap.found)(tree, &file.text) {
            for n in counted(&found.value, s) {
                seen.entry(n.key.clone()).or_insert_with(|| (n, Vec::new())).1.push((&file.rel, found.row));
            }
        }
    }
    seen
}

/// What `value` counts as: itself when it is large enough, or else, for an
/// object too small or only of options, the strings in it — the message in
/// `{"error": "…"}` is the same rule as the one in `raise Refused("…")`.
fn counted(value: &LiteralValue, s: &Settings) -> Vec<Normal> {
    let n = normalise(value);
    let allowed = [&n.text, &n.key].iter().any(|t| s.allow.contains(*t));
    match value {
        LiteralValue::Map(_) if n.size >= s.min_entries => {
            if allowed {
                Vec::new()
            } else {
                vec![n]
            }
        }
        LiteralValue::Map(entries) => entries.iter().flat_map(|(_, v)| counted(v, s)).collect(),
        LiteralValue::List(items) => items.iter().flat_map(|v| counted(v, s)).collect(),
        LiteralValue::Text(_) if n.size >= s.min_words && !allowed => vec![n],
        LiteralValue::Text(_) | LiteralValue::Atom(_) => Vec::new(),
    }
}

fn with_default(mut schema: Json, default: u64) -> Json {
    if let Some(object) = schema.as_object_mut() {
        object.insert("default".to_owned(), default.into());
    }
    schema
}

fn finding(n: &Normal, files: &BTreeSet<&str>, rel: &str, row: usize) -> Finding {
    let others: Vec<&str> = files.iter().copied().filter(|f| *f != rel).collect();
    let shown = others.iter().take(3).copied().collect::<Vec<_>>().join(", ");
    let more = others.len().saturating_sub(3);
    let more = if more > 0 { format!(" and {more} more") } else { String::new() };
    let message = format!(
        "{} is written by hand in {} files (here, and in {shown}{more}) — name it once, as a constant, an error type or a builder, so a change to the rule reaches every copy",
        n.shown,
        files.len()
    );
    let rule = if n.object { "repeated-object" } else { "repeated-string" };
    let line = u32::try_from(row.saturating_add(1)).unwrap_or(u32::MAX);
    Finding::new(ID, rule, Severity::Low, rel, line, &n.key, &message)
}

#[cfg(test)]
mod tests;
