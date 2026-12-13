//! `calls`: call boundaries (#17). `layers` governs imports; many boundaries
//! are about calls instead: `fetch` is a global, `os.environ` comes with an
//! import every module has, a database client arrives through a shared
//! object. The repository names a pattern and the files allowed to make it;
//! a match anywhere else is a finding.
//!
//! Matched line by line on code with comments and the contents of string
//! literals blanked, both taken from the tree: a pattern in a comment or
//! inside a string is not a call. A template's substitutions stay code.
use regex::Regex;

use super::context::{Ctx, SourceFile};
use super::fields::{Object, Problems, nonempty};
use super::finding::{Finding, Severity};
use super::glob::matches_any;
use super::{Check, Output};
use crate::lang::{self, modules::strings_of};

#[cfg(test)]
mod tests;

pub struct Calls;

struct Rule {
    name: String,
    pattern: Regex,
    allowed_in: Vec<String>,
    /// Pack ids; None is every language.
    languages: Option<Vec<String>>,
    severity: Severity,
    because: Option<String>,
}

const KEYS: &[&str] = &["name", "pattern", "allowedIn", "languages", "severity", "because", "decision"];

fn rules(settings: &Object) -> Result<Vec<Rule>, String> {
    let mut p = Problems::default();
    p.unknown(settings, &["rules"], "");
    let mut out = Vec::new();
    for (n, (at, rule)) in p.rules(settings).into_iter().enumerate() {
        p.unknown(rule, KEYS, &at);
        let pattern = match p.string(rule, "pattern", &at) {
            Some(src) => p.regex(&src, &format!("{at}.pattern")),
            None if rule.contains_key("pattern") => None,
            None => {
                p.add(&format!("{at}.pattern"), "is required");
                None
            }
        };
        let languages = p.strings(rule, "languages", &at);
        for (i, id) in languages.iter().flatten().enumerate() {
            if !lang::packs().iter().any(|pack| pack.id == id) {
                let ids: Vec<&str> = lang::packs().iter().map(|pack| pack.id).collect();
                p.add(&format!("{at}.languages[{i}]"), &format!("must be one of {}", ids.join(", ")));
            }
        }
        let severities = Severity::ALL.map(Severity::as_str);
        let severity = p.one_of(rule, "severity", &severities, &at);
        let severity = Severity::ALL.into_iter().find(|s| Some(s.as_str()) == severity.as_deref());
        let allowed_in = p.required(rule, "allowedIn", &at);
        let (name, because) = (p.string(rule, "name", &at), p.string(rule, "because", &at));
        // Read by decision-records, which owns what a decision is (#149); typed here.
        p.string(rule, "decision", &at);
        if let Some(pattern) = pattern {
            let name = name.unwrap_or_else(|| format!("rule {}", n + 1));
            let severity = severity.unwrap_or(Severity::Medium);
            out.push(Rule { name, pattern, allowed_in, languages, severity, because });
        }
    }
    p.into_result(out)
}

impl Check for Calls {
    fn id(&self) -> &'static str {
        "calls"
    }
    fn title(&self) -> &'static str {
        "Calls stay inside their boundary"
    }
    fn description(&self) -> &'static str {
        "A call pattern the repository allows only in named files, made somewhere else."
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
        let languages: Vec<&str> = lang::packs().iter().map(|pack| pack.id).collect();
        serde_json::json!({
            "rules": {
                "type": "array",
                "items": {
                    "type": "object",
                    "required": ["pattern", "allowedIn"],
                    "properties": {
                        "name": { "type": "string" },
                        "pattern": {
                            "type": "string",
                            "description": "A regular expression over code (comments and string contents blanked).",
                        },
                        "allowedIn": nonempty("Globs: the only files that may make the call."),
                        "languages": { "type": "array", "items": { "enum": languages } },
                        "severity": { "enum": Severity::ALL.map(Severity::as_str) },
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
        ctx.runtime_findings(|f| outside(f, &rules))
    }
}

fn outside(file: &SourceFile, rules: &[Rule]) -> Vec<Finding> {
    let applicable: Vec<&Rule> = rules
        .iter()
        .filter(|r| r.languages.as_ref().is_none_or(|ls| ls.iter().any(|l| l == file.pack.id)))
        .filter(|r| !matches_any(&file.rel, &r.allowed_in))
        .collect();
    if applicable.is_empty() || file.pack.caps.modules.is_none() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (i, line) in structure(file).iter().enumerate() {
        let at = u32::try_from(i.saturating_add(1)).unwrap_or(u32::MAX);
        for rule in &applicable {
            for m in rule.pattern.find_iter(line) {
                let because = rule.because.as_ref().map(|b| format!(" ({b})")).unwrap_or_default();
                let key = format!("{}|{}", rule.name, m.as_str());
                let message = format!("{} — {}{because}", m.as_str().trim(), rule.name);
                out.push(Finding::new("calls", "outside-boundary", rule.severity, &file.rel, at, &key, &message));
            }
        }
    }
    out
}

/// The file's lines with comments and string contents blanked to spaces.
fn structure(file: &SourceFile) -> Vec<String> {
    let parsed = file.parsed();
    let mut blank = parsed.comments.clone();
    if let Some(tree) = parsed.tree.as_ref() {
        blank.extend(strings_of(file.pack, &file.rel, tree, &file.text));
    }
    // A docstring is both a comment and a string: overlapping spans are fine
    // to `blank_comments` as long as they are in order of their start.
    blank.sort_by_key(|s| (s.start_byte, s.end_byte));
    lang::blank_comments(&file.raw, &blank)
}
