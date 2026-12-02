//! `versions` (#151). One version written in many places — the manifests,
//! the changelog's newest release, an Action's pin, an install command in the
//! docs — disagreeing. Off until the repository names its `sources`.
//!
//! A source is a file and, optionally, a pattern whose first group is the
//! version; its first match is read. With no pattern a manifest's own field
//! is: `package.json`'s `version`, `Cargo.toml`'s and `pyproject.toml`'s
//! `version` under `[package]` / `[project]` / `[tool.poetry]`.
//!
//!   disagrees  a source whose version is not the one most sources have;
//!   unread     a source whose file is gone or whose pattern matches nothing:
//!              the check would otherwise pass by reading nothing.
use std::collections::BTreeMap;

use regex::Regex;
use serde_json::{Map, Value};

use super::context::Ctx;
use super::fields::Problems;
use super::finding::{Finding, Severity};
use super::{Check, Output};

#[cfg(test)]
mod tests;

pub struct Versions;

const ID: &str = "versions";
const SOURCES: &str = "sources";

struct Source {
    file: String,
    pattern: Option<Regex>,
    /// As written in the config: part of the finding's key.
    written: String,
}

impl Check for Versions {
    fn id(&self) -> &'static str {
        ID
    }
    fn title(&self) -> &'static str {
        "One version, wherever it is written"
    }
    fn description(&self) -> &'static str {
        "A version in the manifests, the changelog or the docs that disagrees with the one most of the named sources have."
    }
    fn per_file(&self) -> bool {
        false
    }
    fn validate(&self, settings: &Map<String, Value>) -> Result<(), String> {
        sources(settings).map(|_| ())
    }
    fn settings(&self) -> Value {
        serde_json::json!({
            SOURCES: {
                "type": "array",
                "description": "Where the version is written: a file from the root and, optionally, a pattern whose first group is the version (its first match is read). With no pattern, a manifest's own version field. Off until set.",
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["file"],
                    "properties": { "file": { "type": "string" }, "pattern": { "type": "string" } },
                },
            },
        })
    }
    fn run(&self, ctx: &Ctx, settings: &Map<String, Value>) -> Vec<Output> {
        let Ok(sources) = sources(settings) else { return Vec::new() };
        let read: Vec<(&Source, Option<String>)> = sources.iter().map(|s| (s, version(ctx, s))).collect();
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        for value in read.iter().filter_map(|(_, v)| v.as_deref()) {
            *counts.entry(value).or_default() += 1;
        }
        let first = read.iter().find_map(|(_, v)| v.as_deref()).unwrap_or_default();
        let most = counts.iter().max_by_key(|(v, n)| (**n, **v == first)).map_or(first, |(v, _)| *v);
        let mut out = Vec::new();
        for (source, value) in &read {
            let key = format!("{}:{}", source.file, source.written);
            let found = match value.as_deref() {
                None => {
                    let message = format!(
                        "No version is read from `{}`: the file is gone or the pattern matches nothing.",
                        source.file
                    );
                    Finding::new(ID, "unread", Severity::Medium, &source.file, 0, &format!("unread:{key}"), &message)
                }
                Some(v) if v != most => {
                    let message = format!("`{}` says {v} where the other sources say {most}.", source.file);
                    Finding::new(
                        ID,
                        "disagrees",
                        Severity::Medium,
                        &source.file,
                        0,
                        &format!("disagrees:{key}"),
                        &message,
                    )
                }
                Some(_) => continue,
            };
            out.push(Output::Finding(found));
        }
        out
    }
}

fn sources(settings: &Map<String, Value>) -> Result<Vec<Source>, String> {
    let mut p = Problems::default();
    p.unknown(settings, &[SOURCES], "");
    let list = settings.get(SOURCES).map(|v| v.as_array().ok_or("sources: must be an array")).transpose()?;
    let mut out = Vec::new();
    for (i, entry) in list.into_iter().flatten().enumerate() {
        let at = format!("{SOURCES}[{i}]");
        let Some(object) = entry.as_object() else {
            p.add(&at, "must be an object");
            continue;
        };
        p.unknown(object, &["file", "pattern"], &at);
        let file = p.string(object, "file", &at);
        let written = p.string(object, "pattern", &at);
        let pattern = written.as_deref().and_then(|w| p.regex(w, &format!("{at}.pattern")));
        match file {
            Some(file) => out.push(Source { file, pattern, written: written.unwrap_or_default() }),
            None => p.add(&format!("{at}.file"), "is required"),
        }
    }
    p.into_result(out)
}

fn version(ctx: &Ctx, source: &Source) -> Option<String> {
    let (_, text) =
        ctx.read_tree(std::slice::from_ref(&source.file)).into_iter().find(|(rel, _)| *rel == source.file)?;
    match &source.pattern {
        Some(re) => re.captures(&text)?.get(1).map(|m| m.as_str().to_owned()),
        None => manifest_version(&source.file, &text),
    }
}

/// A manifest's own version field.
fn manifest_version(file: &str, text: &str) -> Option<String> {
    if file.ends_with("package.json") {
        let json: Value = serde_json::from_str(text).ok()?;
        return json.get("version")?.as_str().map(str::to_owned);
    }
    let mut table = "";
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            table = line;
        } else if ["[package]", "[project]", "[tool.poetry]"].contains(&table) {
            let Some((key, value)) = line.split_once('=') else { continue };
            if key.trim() == "version" {
                return Some(value.trim().trim_matches(['"', '\'']).to_owned());
            }
        }
    }
    None
}
