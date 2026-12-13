//! `size`: size as a proxy for cohesion; a 2,000-line module is several
//! modules that have not been separated yet. Counts non-blank code lines
//! (comments blanked from the tree).
//!
//!   file      a file over `maxFileLines` (default 400), every language;
//!   function  a function over `maxFunctionLines` (default 80), in every
//!             language with the `functions` capability.
//!
//! Both are measured: the baseline keeps the size, and a file or function
//! already too big fails again when it grows.
use serde_json::{Map, Value};

use super::context::{Ctx, SourceFile};
use super::fields::integer;
use super::finding::{Finding, Severity};
use super::{Check, Output};
use crate::lang::functions::functions_of;

pub struct Size;

const FILE_LINES: (&str, u64) = ("maxFileLines", 400);
const FUNCTION_LINES: (&str, u64) = ("maxFunctionLines", 80);

impl Check for Size {
    fn id(&self) -> &'static str {
        "size"
    }
    fn title(&self) -> &'static str {
        "Modules and functions stay small"
    }
    fn description(&self) -> &'static str {
        "Files over the line limit, and functions over the function limit, in Python, TS/JS and Julia. Growth of an over-limit one fails."
    }
    fn per_file(&self) -> bool {
        true
    }
    fn by_chunk(&self) -> bool {
        true
    }
    fn validate(&self, settings: &Map<String, Value>) -> Result<(), String> {
        validate_settings(settings, &[(FILE_LINES.0, Setting::Limit), (FUNCTION_LINES.0, Setting::Limit)])
    }
    fn settings(&self) -> serde_json::Value {
        serde_json::json!({
            (FILE_LINES.0): integer(1, &format!("Code lines a file may have (default {}).", FILE_LINES.1)),
            (FUNCTION_LINES.0): integer(1, &format!("Code lines a function may have (default {}).", FUNCTION_LINES.1)),
        })
    }
    fn run(&self, ctx: &Ctx, settings: &Map<String, Value>) -> Vec<Output> {
        let max_file = limit(settings, FILE_LINES);
        let max_function = limit(settings, FUNCTION_LINES);
        let mut out = Vec::new();
        for file in ctx.files.iter().filter(|f| !f.is_test) {
            let code = file.code();
            let n = count_code(code.iter());
            if n > max_file {
                let message = format!("{n} code lines (limit {max_file})");
                out.push(measured(Finding::new("size", "file", Severity::Medium, &file.rel, 1, "file", &message), n));
            }
            out.extend(functions(file, max_function));
        }
        out.into_iter().map(Output::Finding).collect()
    }
}

fn functions(file: &SourceFile, max: u64) -> Vec<Finding> {
    let Some(tree) = file.parsed().tree.as_ref() else { return Vec::new() };
    let code = file.code();
    let mut out = Vec::new();
    for f in functions_of(file.pack, tree, &file.text) {
        let lines = code.get(f.span.start_line..=f.span.end_line).unwrap_or_default();
        let n = count_code(lines.iter());
        if n <= max {
            continue;
        }
        let message = format!("{}() is {n} code lines (limit {max})", f.name);
        let line = line_of(f.span.start_line);
        out.push(measured(Finding::new("size", "function", Severity::Medium, &file.rel, line, &f.name, &message), n));
    }
    out
}

/// Non-blank lines of code, comments already blanked.
pub(super) fn count_code<'a>(lines: impl Iterator<Item = &'a String>) -> u64 {
    lines.filter(|l| !l.trim().is_empty()).fold(0, |n, _| n.saturating_add(1))
}

fn measured(mut finding: Finding, measure: u64) -> Finding {
    finding.measure = Some(measure);
    finding
}

/// A 0-based row as a 1-based line.
pub(super) fn line_of(row: usize) -> u32 {
    u32::try_from(row.saturating_add(1)).unwrap_or(u32::MAX)
}

/// What a setting must be.
#[derive(Clone, Copy)]
pub(super) enum Setting {
    /// An integer of at least 1.
    Limit,
    Flag,
    /// Health points: a number over 0 and at most 9, the score's whole range.
    Points,
}

/// Refuses an unknown setting and a value of the wrong type: a misspelt or
/// mistyped setting must not fall back silently to its default.
pub(super) fn validate_settings(settings: &Map<String, Value>, known: &[(&str, Setting)]) -> Result<(), String> {
    for (key, value) in settings {
        let Some((_, kind)) = known.iter().find(|(name, _)| name == key) else {
            return Err(format!("{key}: unknown setting"));
        };
        match kind {
            Setting::Limit if !value.as_u64().is_some_and(|n| n >= 1) => {
                return Err(format!("{key}: must be an integer of at least 1"));
            }
            Setting::Flag if !value.is_boolean() => return Err(format!("{key}: must be true or false")),
            Setting::Points if !value.as_f64().is_some_and(|n| n > 0.0 && n <= 9.0) => {
                return Err(format!("{key}: must be a number over 0 and at most 9"));
            }
            _ => {}
        }
    }
    Ok(())
}

/// A validated limit, or its default.
pub(super) fn limit(settings: &Map<String, Value>, (name, default): (&str, u64)) -> u64 {
    settings.get(name).and_then(Value::as_u64).unwrap_or(default)
}

#[cfg(test)]
mod tests;
