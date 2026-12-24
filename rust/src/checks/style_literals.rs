//! `style-literals`: sizes, colours and stacking orders typed by hand into
//! style objects (`style={{ padding: 12, color: "#333", zIndex: 1000 }}`) and
//! stylesheets (`padding: 12px`, in a `.css` file, a `<style>` block or a
//! string of code that holds CSS).
//! A design system gives each one from a token, one shared scale for spacing,
//! type, colour and z-index; a value typed beside it drifts from the scale,
//! and is where overflow, theme and overlay bugs come from. Counted per file
//! and kind and ratcheted like `escape-hatches`: the count may only fall, so
//! the debt is paid down and new code takes its values from tokens.
//!
//! What a style object is, and which of its values are literals, is the
//! language pack's (`styles`); a name, a member, a call or `var(--…)` is a
//! token and never counted. What a stylesheet declares is `lang::stylesheet`'s
//! to say (#141); a custom property there is the token being defined. What the
//! tree's tokens are is `custom_properties`' to say (#146): a value equal to
//! one is told its name, and a token read that nothing defines is a finding
//! of its own. Tests are not scanned: a fixture's style is not the product's.
use serde_json::{Map, Value, json};

use super::context::{Ctx, SourceFile, StyleFile};
use super::custom_properties::Properties;
use super::finding::{Finding, Severity};
use super::glob::matches_any;
use super::{Check, Output};

mod rules;
mod sheets;
mod tokens;

use crate::lang::styles::camel;
use crate::lang::stylesheet::embedded::Reach;
use crate::lang::stylesheet::{Declaration, is_page, parts};
use rules::{ALLOW, Found, KINDS, Rules, SIZES, UNDEFINED};
use tokens::Undefined;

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
                "sizes" | "allow" | "tokens" | "supplied" => strings(key, value).map(|_| ())?,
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
            "supplied": {
                "type": "array",
                "items": { "type": "string" },
                "description": "Custom properties a package or a host page defines (`--theme-*`; `*` matches any run of characters), so that reading one here is no mistake. Without this setting a token nothing defines is reported only where the repository defines the rest of its family and brings in no stylesheet it does not hold; with it, even empty, every one not listed is.",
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
        let supplied = settings.contains_key("supplied").then(|| list("supplied", &[]));
        let run = Run { rules, tokens, supplied, properties: ctx.properties };
        let objects = ctx.files.iter().filter(|f| !f.is_test).flat_map(|f| run.scan(f));
        let sheets = ctx.stylesheets.iter().filter(|s| !s.is_test).flat_map(|s| run.scan_sheet(s));
        objects.chain(sheets).map(Output::Finding).collect()
    }
}

fn strings<'v>(key: &str, value: &'v Value) -> Result<Vec<&'v str>, String> {
    let err = || format!("{key}: expected an array of strings");
    value.as_array().ok_or_else(err)?.iter().map(|v| v.as_str().ok_or_else(err)).collect()
}

/// One run's settings, and the tokens of the tree it runs over.
struct Run<'a> {
    rules: Rules,
    tokens: Vec<String>,
    supplied: Option<Vec<String>>,
    properties: Option<&'a Properties<'a>>,
}

impl Run<'_> {
    fn scan(&self, file: &SourceFile) -> Vec<Finding> {
        let Some(cap) = file.pack.caps.styles else { return Vec::new() };
        let Some(tree) = file.parsed().tree.as_ref() else { return Vec::new() };
        let mut place = Place::new(self, &file.rel);
        for v in (cap.values)(tree, &file.text) {
            let parts = tokens::object_parts(&v.property, &v.value);
            let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
            place.typed(v.row, &v.property, &parts, || self.rules.judge(&v));
            place.read(v.row, v.value.as_str());
        }
        let sheets = if (cap.may_hold_sheets)(&file.text) { (cap.sheets)(tree, &file.text) } else { Vec::new() };
        for sheet in sheets {
            place.page = sheet.reach == Reach::Page;
            sheet.declarations.iter().for_each(|d| place.declared(d));
        }
        place.out
    }

    fn scan_sheet(&self, file: &StyleFile) -> Vec<Finding> {
        let mut place = Place::new(self, &file.rel);
        place.page = is_page(&file.rel);
        file.sheet().declarations.iter().for_each(|d| place.declared(d));
        place.out
    }
}

/// One file's findings, as its declarations are read in order.
struct Place<'r> {
    run: &'r Run<'r>,
    rel: &'r str,
    /// A file that defines the tokens: its literals are the scale.
    scale: bool,
    /// What is read now is a whole page's: `tokens::Typed::page`.
    page: bool,
    undefined: Option<Undefined<'r>>,
    out: Vec<Finding>,
}

impl<'r> Place<'r> {
    fn new(run: &'r Run<'r>, rel: &'r str) -> Place<'r> {
        let ignored = run.rules.ignore.iter().any(|k| k == UNDEFINED);
        let properties = run.properties.filter(|_| !ignored);
        let undefined = properties.map(|p| Undefined::new(p, run.supplied.as_deref()));
        Place { run, rel, scale: matches_any(rel, &run.tokens), page: false, undefined, out: Vec::new() }
    }

    /// The findings of one declaration, in a stylesheet or in a string of code.
    fn declared(&mut self, d: &Declaration) {
        let rules = &self.run.rules;
        self.typed(d.row, &camel(&d.property), &parts(&d.value), || rules.judge_declaration(d));
        self.read(d.row, &d.value);
    }

    /// The findings of one value typed by hand. Keyed by kind alone: the
    /// count per file is the mark, and a value moved from `margin` to
    /// `padding` is not new debt.
    fn typed(&mut self, row: usize, property: &str, parts: &[&str], judge: impl FnOnce() -> Vec<Found>) {
        if self.scale {
            return;
        }
        for found in judge() {
            let value = tokens::Typed { rel: self.rel, page: self.page, property, parts };
            let named = self.run.properties.and_then(|p| tokens::named(p.index(), &self.run.rules, &value, &found));
            let message = format!("{}: {}", found.shown, named.as_deref().unwrap_or(&found.said));
            let severity = if found.kind == "z-index" { Severity::Medium } else { Severity::Low };
            self.out.push(Finding::new(ID, found.kind, severity, self.rel, line(row), found.kind, &message));
        }
    }

    /// The findings of the tokens one value reads.
    fn read(&mut self, row: usize, value: &str) {
        // The tree is read the first time it is asked about: not for a file that reads no token.
        if let Some(undefined) = self.undefined.as_mut().filter(|_| value.contains("--")) {
            self.out.extend(undefined.read(self.rel, row, value));
        }
    }
}

fn line(row: usize) -> u32 {
    u32::try_from(row + 1).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_embedded;
#[cfg(test)]
mod tests_sheets;
#[cfg(test)]
mod tests_tokens;
