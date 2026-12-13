//! `layers`: separation of concerns as a fitness function. The repository
//! declares its layers in its config; an import that crosses one the wrong
//! way is a finding. Nothing here knows any repository's layers.
//!
//! `forbid` patterns are matched against the import's target as written and,
//! for a relative import, the repository path it resolves to (extension
//! dropped), so `../db` and `src/db` are the same thing to a rule. A rule
//! about packages rather than paths (`"match": "specifier"`) tests the target
//! alone; `"match": "path"` the resolved path alone.
use regex::Regex;

use super::context::{Ctx, SourceFile};
use super::finding::{Finding, Severity};
use super::{Check, Output};
use crate::lang::modules::imports_of;

#[cfg(test)]
mod tests;

use super::fields::{Object, Problems, list, nonempty};
use super::glob::matches_any;

pub struct Layers;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Match {
    Both,
    Specifier,
    Path,
}

struct Rule {
    name: String,
    files: Vec<String>,
    except: Vec<String>,
    forbid: Vec<Regex>,
    test: Match,
    because: Option<String>,
}

const KEYS: &[&str] = &["name", "files", "except", "forbid", "match", "because", "decision"];

fn rules(settings: &Object) -> Result<Vec<Rule>, String> {
    let mut p = Problems::default();
    p.unknown(settings, &["rules"], "");
    let mut out = Vec::new();
    for (n, (at, rule)) in p.rules(settings).into_iter().enumerate() {
        p.unknown(rule, KEYS, &at);
        let forbid = p.required(rule, "forbid", &at);
        let forbid = forbid.iter().enumerate().filter_map(|(i, f)| p.regex(f, &format!("{at}.forbid[{i}]"))).collect();
        let test = match p.one_of(rule, "match", &["both", "specifier", "path"], &at).as_deref() {
            Some("specifier") => Match::Specifier,
            Some("path") => Match::Path,
            _ => Match::Both,
        };
        out.push(Rule {
            name: p.string(rule, "name", &at).unwrap_or_else(|| format!("rule {}", n + 1)),
            files: p.required(rule, "files", &at),
            except: p.strings(rule, "except", &at).unwrap_or_default(),
            forbid,
            test,
            because: p.string(rule, "because", &at),
        });
        // Read by decision-records, which owns what a decision is (#149); typed here.
        p.string(rule, "decision", &at);
    }
    p.into_result(out)
}

impl Check for Layers {
    fn id(&self) -> &'static str {
        "layers"
    }
    fn title(&self) -> &'static str {
        "Layers are kept apart"
    }
    fn description(&self) -> &'static str {
        "Imports that cross a layer boundary the repository declares in its config."
    }
    fn reads(&self) -> super::Reads {
        super::Reads::Code(&[super::Need::MODULES])
    }
    fn per_file(&self) -> bool {
        true
    }
    fn by_chunk(&self) -> bool {
        true
    }
    fn validate(&self, settings: &serde_json::Map<String, serde_json::Value>) -> Result<(), String> {
        rules(settings).map(|_| ())
    }
    fn settings(&self) -> serde_json::Value {
        serde_json::json!({
            "rules": {
                "type": "array",
                "items": {
                    "type": "object",
                    "required": ["files", "forbid"],
                    "properties": {
                        "name": { "type": "string" },
                        "files": nonempty("Globs: the files the rule governs."),
                        "except": list("Globs: files among them the rule does not govern."),
                        "forbid": nonempty("Regular expressions over the import specifier and its resolved path."),
                        "match": { "enum": ["both", "specifier", "path"] },
                        "because": { "type": "string" },
                        "decision": { "type": "string", "description": "The decision record this rule enforces (#149), a path from the root." },
                    },
                    "additionalProperties": false,
                },
            },
        })
    }
    fn run(&self, ctx: &Ctx, settings: &serde_json::Map<String, serde_json::Value>) -> Vec<Output> {
        let rules = rules(settings).unwrap_or_default();
        if rules.is_empty() {
            return Vec::new();
        }
        ctx.runtime_findings(|f| crossings(f, &rules))
    }
}

fn crossings(file: &SourceFile, rules: &[Rule]) -> Vec<Finding> {
    let applicable: Vec<&Rule> =
        rules.iter().filter(|r| matches_any(&file.rel, &r.files) && !matches_any(&file.rel, &r.except)).collect();
    let (Some(cap), Some(tree)) = (file.pack.caps.modules, file.parsed().tree.as_ref()) else { return Vec::new() };
    if applicable.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for import in imports_of(file.pack, &file.rel, tree, &file.text) {
        let spec = import.target.as_str();
        let resolved = (cap.relative)(spec, &file.rel);
        for rule in &applicable {
            let mut subjects = Vec::new();
            if rule.test != Match::Path {
                subjects.push(spec);
            }
            if let (true, Some(path)) = (rule.test != Match::Specifier, resolved.as_deref()) {
                subjects.push(path);
            }
            if !rule.forbid.iter().any(|re| subjects.iter().any(|s| re.is_match(s))) {
                continue;
            }
            let because = rule.because.as_ref().map(|b| format!(" ({b})")).unwrap_or_default();
            let line = u32::try_from(import.line.saturating_add(1)).unwrap_or(u32::MAX);
            out.push(Finding::new(
                "layers",
                "forbidden-import",
                Severity::High,
                &file.rel,
                line,
                &format!("{}|{spec}", rule.name),
                &format!("imports {spec} — {}{because}", rule.name),
            ));
        }
    }
    out
}
