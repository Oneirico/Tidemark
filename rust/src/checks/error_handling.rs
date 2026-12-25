//! `error-handling`: fail loudly, at the right layer. Two rules:
//!
//! - `broad-catch`: `except Exception`, a bare `except:` — catches the bug
//!   along with the failure it meant to handle;
//! - `swallowed`: a handler that does nothing: `except …: pass`, an empty
//!   `catch {}`, `.catch(() => {})`, Julia's `catch; end`, and Python's
//!   `with contextlib.suppress(Exception):`. The error is gone and so is the
//!   evidence;
//! - `masked`: a handler that answers the failure with a literal or a default
//!   (`catch { return [] }`, `Err(_) => Ok(Vec::new())`): the caller gets what
//!   looks like a real answer;
//! - `log-rethrow`: a handler whose only statements are a log line and a
//!   rethrow. The error goes on unchanged, logged once per layer it crosses.
//!   One that adds context (`raise … from e`, `{ cause: e }`) is not counted.
//!
//! A linter's own suppression (`# noqa: BLE001`) does not waive these: that
//! comment is exactly the habit this check counts; `tidemark: allow` does. A
//! handler whose author wrote down why (a comment on the handler or its first
//! statement) is still counted, one severity lower: documented, not hidden.
//! How each language writes a handler is its pack's (`text.handler`).
use serde_json::{Map, Value};

use super::context::{Ctx, SourceFile};
use super::escape_hatches::severity;
use super::finding::Finding;
use super::{Check, Output};
use crate::lang::Span;
use crate::lang::text::{Fault, Handler, each_node};

pub struct ErrorHandling;

const ID: &str = "error-handling";

impl Check for ErrorHandling {
    fn id(&self) -> &'static str {
        ID
    }
    fn title(&self) -> &'static str {
        "Errors fail loudly"
    }
    fn description(&self) -> &'static str {
        "Broad exception handlers, and handlers that swallow, mask, or only log and rethrow the error."
    }
    fn reads(&self) -> super::Reads {
        super::Reads::Code(&[super::Need::HANDLERS])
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
        // A test that swallows an error is testing that it is thrown.
        ctx.files.iter().filter(|f| !f.is_test).flat_map(scan).map(Output::Finding).collect()
    }
}

fn scan(file: &SourceFile) -> Vec<Finding> {
    let Some(cap) = file.pack.caps.text else { return Vec::new() };
    let Some(describe) = cap.handler else { return Vec::new() };
    let parsed = file.parsed();
    let Some(tree) = parsed.tree.as_ref() else { return Vec::new() };
    let mut out = Vec::new();
    each_node(tree, |n| {
        if let Some(h) = describe(&n, &file.text) {
            out.push(finding(file, &parsed.comments, h));
        }
    });
    let calls = cap.handler_calls.map(|read| read(tree, &file.text)).unwrap_or_default();
    out.extend(calls.into_iter().map(|h| finding(file, &parsed.comments, h)));
    out
}

fn finding(file: &SourceFile, comments: &[Span], h: Handler) -> Finding {
    let rule = match h.fault {
        Fault::Swallowed => "swallowed",
        Fault::Broad => "broad-catch",
        Fault::Masked => "masked",
        Fault::LogRethrow => "log-rethrow",
    };
    let mut severity = severity(h.level);
    if documented(&file.text, comments, h.why) {
        severity = severity.down();
    }
    let line = u32::try_from(h.row + 1).unwrap_or(u32::MAX);
    Finding::new(ID, rule, severity, &file.rel, line, &h.key, &h.message)
}

/// A comment inside the handler's `why` bytes, or trailing on their last line.
fn documented(text: &str, comments: &[Span], (from, to): (usize, usize)) -> bool {
    let last_row = text.get(..to).unwrap_or_default().matches('\n').count();
    comments
        .iter()
        .any(|c| (from <= c.start_byte && c.start_byte < to) || (c.start_byte >= to && c.start_line == last_row))
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_shell;
#[cfg(test)]
mod tests_suppress;
