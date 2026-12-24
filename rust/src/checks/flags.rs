//! `flags` (#153). Feature flags and config keys defined and never read, or
//! read and never defined: `env` does this for the environment against
//! `.env.example`; a flag file is the same idea with another source.
//!
//!   unread     a key of a `defined` file that no code reads: a switch that
//!              switches nothing;
//!   undefined  a read (the `read` pattern's first group, or its whole
//!              match) of a key no file
//!              defines: a switch that is always off, or a typo.
//!
//! A definition is a top-level key of a JSON file `defined` names. A read is
//! matched on code with comments blanked, strings kept: `flag("x")` in a
//! comment is not a read. A component's markup is read too: a flag is often
//! read there and nowhere else. Off until both are set.
use std::collections::{BTreeMap, BTreeSet};

use regex::Regex;
use serde_json::{Map, Value};

use super::context::Ctx;
use super::fields::{Problems, list};
use super::finding::{Finding, Severity};
use super::glob::matches_any;
use super::{Check, Output};

#[cfg(test)]
mod tests;

pub struct Flags;

const ID: &str = "flags";
const DEFINED: &str = "defined";
const READ: &str = "read";

impl Check for Flags {
    fn id(&self) -> &'static str {
        ID
    }
    fn title(&self) -> &'static str {
        "Every flag defined is read, and every flag read is defined"
    }
    fn description(&self) -> &'static str {
        "A feature flag a flag file defines and no code reads, or that code reads and no flag file defines."
    }
    fn reads(&self) -> super::Reads {
        super::Reads::Code(&[])
    }
    fn per_file(&self) -> bool {
        false
    }
    fn validate(&self, settings: &Map<String, Value>) -> Result<(), String> {
        let mut p = Problems::default();
        p.unknown(settings, &[DEFINED, READ], "");
        p.strings(settings, DEFINED, "");
        if let Some(pattern) = p.string(settings, READ, "") {
            p.regex(&pattern, READ);
        }
        p.into_result(())
    }
    fn settings(&self) -> Value {
        serde_json::json!({
            DEFINED: list("Globs of JSON files whose top-level keys are the flags. Off until set, with `read`."),
            READ: { "type": "string", "description": "A pattern over code (comments blanked) whose first group (or, with none, whole match) is a flag read, e.g. `isEnabled\\(\"([\\w.-]+)\"\\)`. Off until set, with `defined`." },
        })
    }
    fn run(&self, ctx: &Ctx, settings: &Map<String, Value>) -> Vec<Output> {
        let defined_globs: Vec<String> = settings
            .get(DEFINED)
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).map(str::to_owned).collect())
            .unwrap_or_default();
        let read = settings.get(READ).and_then(Value::as_str).and_then(|p| Regex::new(p).ok());
        let Some(read) = read.filter(|_| !defined_globs.is_empty()) else { return Vec::new() };
        let defined = definitions(ctx, &defined_globs);
        let mut reads: BTreeMap<String, (String, u32)> = BTreeMap::new();
        for file in ctx.files.iter().filter(|f| !matches_any(&f.rel, &defined_globs)) {
            for (i, line) in file.code_and_markup().iter().enumerate() {
                for name in read.captures_iter(line).filter_map(|c| c.get(1).or_else(|| c.get(0))) {
                    let at = (file.rel.clone(), u32::try_from(i + 1).unwrap_or(u32::MAX));
                    reads.entry(name.as_str().to_owned()).or_insert(at);
                }
            }
        }
        let mut out = Vec::new();
        for (name, file) in defined.iter().filter(|(name, _)| !reads.contains_key(*name)) {
            let message = format!("The flag `{name}` is defined and no code reads it: remove it, or read it.");
            out.push(Finding::new(ID, "unread", Severity::Low, file, 0, &format!("unread:{name}"), &message));
        }
        for (name, (file, line)) in reads.iter().filter(|(name, _)| !defined.contains_key(*name)) {
            let message = format!("The flag `{name}` is read and no flag file defines it: it is always off.");
            out.push(Finding::new(
                ID,
                "undefined",
                Severity::Medium,
                file,
                *line,
                &format!("undefined:{name}"),
                &message,
            ));
        }
        out.into_iter().map(Output::Finding).collect()
    }
}

/// Each flag, with the file that first defines it.
fn definitions(ctx: &Ctx, globs: &[String]) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let mut seen = BTreeSet::new();
    for (rel, text) in ctx.read_tree(globs) {
        let Ok(Value::Object(keys)) = serde_json::from_str::<Value>(&text) else { continue };
        for key in keys.keys().filter(|k| !k.starts_with('$') && seen.insert((*k).clone())) {
            out.insert(key.clone(), rel.clone());
        }
    }
    out
}
