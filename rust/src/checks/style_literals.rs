//! `style-literals`: sizes, colours and stacking orders typed by hand into
//! style objects (`style={{ padding: 12, color: "#333", zIndex: 1000 }}`) and
//! stylesheets (`padding: 12px`, in a `.css` file or a `<style>` block).
//! A design system gives each one from a token, one shared scale for spacing,
//! type, colour and z-index; a value typed beside it drifts from the scale,
//! and is where overflow, theme and overlay bugs come from. Counted per file
//! and kind and ratcheted like `escape-hatches`: the count may only fall, so
//! the debt is paid down and new code takes its values from tokens.
//!
//! What a style object is, and which of its values are literals, is the
//! language pack's (`styles`); a name, a member, a call or `var(--…)` is a
//! token and never counted. What a stylesheet declares is `lang::stylesheet`'s
//! to say (#141); a custom property there is the token being defined. Tests are not scanned: a fixture's style is not
//! the product's.
use serde_json::{Map, Value, json};

use super::context::{Ctx, SourceFile, StyleFile};
use super::finding::{Finding, Severity};
use super::glob::matches_any;
use super::{Check, Output};

mod rules;
mod sheets;

use crate::lang::styles::camel;
use rules::{ALLOW, Found, KINDS, Rules, SIZES};

pub struct StyleLiterals;

const ID: &str = "style-literals";

impl Check for StyleLiterals {
    fn id(&self) -> &'static str {
        ID
    }
    fn title(&self) -> &'static str {
        "Style values come from tokens"
    }
    fn description(&self) -> &'static str {
        "Sizes, colours and z-index typed by hand into style objects and stylesheets — counted per file, ratcheted so the count only falls."
    }
    fn reads(&self) -> super::Reads {
        super::Reads::Code(&[super::Need::STYLES])
    }
    fn stylesheets(&self) -> bool {
        true
    }
    fn per_file(&self) -> bool {
        true
    }
    fn by_chunk(&self) -> bool {
        true
    }
    fn validate(&self, settings: &Map<String, Value>) -> Result<(), String> {
        for (key, value) in settings {
            match key.as_str() {
                "sizes" | "allow" | "tokens" => strings(key, value).map(|_| ())?,
                "percentages" if value.is_boolean() => {}
                "percentages" => return Err("percentages: expected true or false".into()),
                "ignore" => {
                    for kind in strings(key, value)? {
                        if !KINDS.contains(&kind) {
                            return Err(format!("ignore: {kind} is not a kind ({})", KINDS.join(", ")));
                        }
                    }
                }
                _ => return Err(format!("{key}: unknown setting")),
            }
        }
        Ok(())
    }
    fn settings(&self) -> Value {
        json!({
            "sizes": {
                "type": "array",
                "items": { "type": "string" },
                "default": SIZES,
                "description": "The properties whose numbers are sizes (`fontSize` or `font-size`; `*` matches any run of characters). Replaces the default list.",
            },
            "allow": {
                "type": "array",
                "items": { "type": "string" },
                "default": ALLOW,
                "description": "Size values that are no step on a scale, as written (`0`, `auto`, `1px`). Replaces the default list.",
            },
            "percentages": {
                "type": "boolean",
                "default": true,
                "description": "Whether a percentage (`100%`, `50%`) is allowed as a size.",
            },
            "ignore": {
                "type": "array",
                "items": { "enum": KINDS },
                "description": "Kinds this repository does not count.",
            },
            "tokens": {
                "type": "array",
                "items": { "type": "string" },
                "description": "Globs of the files that define the tokens: their literals are the scale, not debt.",
            },
        })
    }
    fn run(&self, ctx: &Ctx, settings: &Map<String, Value>) -> Vec<Output> {
        let list = |key: &str, default: &[&str]| -> Vec<String> {
            match settings.get(key).and_then(Value::as_array) {
                Some(l) => l.iter().filter_map(Value::as_str).map(str::to_owned).collect(),
                None => default.iter().map(|s| (*s).to_owned()).collect(),
            }
        };
        let rules = Rules {
            sizes: list("sizes", SIZES).iter().map(|p| camel(p)).collect(),
            allow: list("allow", ALLOW),
            percentages: settings.get("percentages").and_then(Value::as_bool).unwrap_or(true),
            ignore: list("ignore", &[]),
        };
        let tokens = list("tokens", &[]);
        let read = |is_test: bool, rel: &str| !is_test && !matches_any(rel, &tokens);
        let objects = ctx.files.iter().filter(|f| read(f.is_test, &f.rel)).flat_map(|f| scan(f, &rules));
        let sheets = ctx.stylesheets.iter().filter(|s| read(s.is_test, &s.rel)).flat_map(|s| scan_sheet(s, &rules));
        objects.chain(sheets).map(Output::Finding).collect()
    }
}

fn strings<'v>(key: &str, value: &'v Value) -> Result<Vec<&'v str>, String> {
    let err = || format!("{key}: expected an array of strings");
    value.as_array().ok_or_else(err)?.iter().map(|v| v.as_str().ok_or_else(err)).collect()
}

fn scan(file: &SourceFile, rules: &Rules) -> Vec<Finding> {
    let Some(cap) = file.pack.caps.styles else { return Vec::new() };
    let Some(tree) = file.parsed().tree.as_ref() else { return Vec::new() };
    let values = (cap.values)(tree, &file.text);
    values.iter().flat_map(|v| rules.judge(v).into_iter().map(|found| finding(&file.rel, v.row, &found))).collect()
}

fn scan_sheet(file: &StyleFile, rules: &Rules) -> Vec<Finding> {
    let declared = &file.sheet().declarations;
    declared
        .iter()
        .flat_map(|d| rules.judge_declaration(d).into_iter().map(|found| finding(&file.rel, d.row, &found)))
        .collect()
}

fn finding(rel: &str, row: usize, found: &Found) -> Finding {
    let line = u32::try_from(row + 1).unwrap_or(u32::MAX);
    // Keyed by kind alone: the count per file is the mark, and a value
    // moved from `margin` to `padding` is not new debt.
    let severity = if found.kind == "z-index" { Severity::Medium } else { Severity::Low };
    Finding::new(ID, found.kind, severity, rel, line, found.kind, &found.message)
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_sheets;
