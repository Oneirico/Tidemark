//! `agent-instructions` (#84): the files agents load as instructions (the
//! list `doc-claims`, `hidden-unicode` and `agent-config` read, #83) decay
//! quietly, and a stale instruction degrades every agent run.
//!
//! - `dead-import`: an `@path` import (Claude Code's and Gemini CLI's syntax
//!   for pulling a file in) whose target the tree does not have: it silently
//!   loads nothing. Keyed by the path;
//! - `placeholder`: a line still holding a template's placeholder —
//!   angle-bracketed prose (`<project name>`), or `TODO`/`TBD` standing alone
//!   as content. The brackets may close on a later line of the paragraph.
//!   Keyed by the placeholder;
//! - `size`: the bytes an agent loads at start-up — a root instruction file
//!   plus everything it imports, transitively, each file once — over
//!   `maxBytes`. Measured like `size`: the baseline keeps it, and it may only
//!   fall. Every byte is paid on every agent turn.
//!
//! Code spans and fenced code are not read: an `@` or a `<T>` there is code.
//! Static: nothing is fetched.
use std::collections::BTreeMap;

use serde_json::{Map, Value};

use super::context::{Ctx, read_small};
use super::fields::{Problems, integer, list};
use super::finding::{Finding, Severity};
use super::instructions;
use super::{Check, Output};
use crate::lang::markdown::{self, Block, Kind};

mod imports;
mod placeholders;
#[cfg(test)]
mod tests;

pub struct AgentInstructions;

const ID: &str = "agent-instructions";
const FILES: &str = "instructionFiles";
const ROOTS: &str = "roots";
const MAX_BYTES: (&str, u64) = ("maxBytes", 16 * 1024);

/// The files an agent loads whenever it starts in the repository, at any
/// depth: the rest of the list (a skill, a sub-agent, a command) is loaded
/// when it is asked for.
const DEFAULT_ROOTS: [&str; 4] = ["AGENTS.md", "CLAUDE.md", "GEMINI.md", ".github/copilot-instructions.md"];

/// Claude Code follows imports five deep.
const DEPTH: usize = 5;

impl Check for AgentInstructions {
    fn id(&self) -> &'static str {
        ID
    }
    fn title(&self) -> &'static str {
        "Agent instructions import what exists, hold no placeholders, and do not grow"
    }
    fn description(&self) -> &'static str {
        "An @path import the tree does not have, a template placeholder left in, and the bytes loaded at start-up over a limit, which may then only fall."
    }
    fn reads(&self) -> super::Reads {
        super::Reads::NoSource
    }
    fn per_file(&self) -> bool {
        false
    }
    fn validate(&self, settings: &Map<String, Value>) -> Result<(), String> {
        let mut problems = Problems::default();
        problems.unknown(settings, &[FILES, ROOTS, MAX_BYTES.0], "");
        problems.strings(settings, FILES, "");
        problems.strings(settings, ROOTS, "");
        if settings.get(MAX_BYTES.0).is_some_and(|v| !v.as_u64().is_some_and(|n| n >= 1)) {
            problems.add(MAX_BYTES.0, "must be an integer of at least 1");
        }
        problems.into_result(())
    }
    fn settings(&self) -> Value {
        serde_json::json!({
            FILES: list("Globs of the files agents load as instructions. Replaces the default list, the one doc-claims, hidden-unicode and agent-config read (AGENTS.md, CLAUDE.md, .claude/skills/**, …)."),
            ROOTS: list("Globs of the instruction files loaded at start-up, whose size counts their imports. Replaces the default list (AGENTS.md, CLAUDE.md, GEMINI.md, .github/copilot-instructions.md, at any depth)."),
            (MAX_BYTES.0): integer(1, &format!("Bytes a root instruction file and its imports may load at start-up (default {}); over it, the size may only fall.", MAX_BYTES.1)),
        })
    }
    fn run(&self, ctx: &Ctx, settings: &Map<String, Value>) -> Vec<Output> {
        let files = instructions::globs(settings, FILES, &instructions::FILES);
        let roots = instructions::globs(settings, ROOTS, &DEFAULT_ROOTS);
        let max = settings.get(MAX_BYTES.0).and_then(Value::as_u64).unwrap_or(MAX_BYTES.1);
        let read: BTreeMap<String, String> =
            instructions::read(ctx, &files).into_iter().filter(|(rel, _)| imports::is_document(rel)).collect();
        let mut out = Vec::new();
        for (rel, text) in &read {
            let found = imports::of(rel, text).into_iter().filter(|i| !ctx.present(&i.path));
            out.extend(found.map(|i| dead(rel, &i)));
            out.extend(placeholders::of(text).into_iter().map(|p| placeholder(rel, &p)));
        }
        for (rel, _) in instructions::read(ctx, &roots) {
            let bytes = loaded(ctx, &read, &rel);
            if bytes > max {
                let message = format!(
                    "{bytes} bytes loaded at start-up, with its imports (limit {max}): every byte is paid on every agent turn; move what is not needed every time into a skill or a linked document."
                );
                let mut f = Finding::new(ID, "size", Severity::Medium, &rel, 1, "size", &message);
                f.measure = Some(bytes);
                out.push(f);
            }
        }
        out.into_iter().map(Output::Finding).collect()
    }
}

fn dead(rel: &str, import: &imports::Import) -> Finding {
    let message = format!(
        "`@{}` imports `{}`, which the tree does not have: the import loads nothing. Point it at the file, or remove it.",
        import.written, import.path
    );
    let key = format!("dead-import:{}", import.path);
    Finding::new(ID, "dead-import", Severity::Medium, rel, import.line, &key, &message)
}

fn placeholder(rel: &str, p: &placeholders::Placeholder) -> Finding {
    let message = format!("`{}` is a template's placeholder: fill it in, or remove it.", p.text);
    let key = format!("placeholder:{}", p.text);
    Finding::new(ID, "placeholder", Severity::Low, rel, p.line, &key, &message)
}

/// The bytes of `root` and of every file it imports, transitively and
/// `DEPTH` deep, each file once: an import cycle is measured once.
fn loaded(ctx: &Ctx, read: &BTreeMap<String, String>, root: &str) -> u64 {
    let text = |rel: &str| -> Option<String> {
        read.get(rel)
            .cloned()
            .or_else(|| ctx.markdown_at(rel).map(|d| d.text.clone()))
            .or_else(|| read_small(ctx.root, rel))
    };
    let mut seen = std::collections::BTreeSet::from([root.to_owned()]);
    let mut level = vec![root.to_owned()];
    let mut bytes = 0u64;
    for depth in 0..=DEPTH {
        let mut next = Vec::new();
        for rel in level {
            let Some(body) = text(&rel) else { continue };
            bytes = bytes.saturating_add(u64::try_from(body.len()).unwrap_or(u64::MAX));
            if depth == DEPTH || !imports::is_document(&rel) {
                continue;
            }
            for import in imports::of(&rel, &body) {
                if seen.insert(import.path.clone()) {
                    next.push(import.path);
                }
            }
        }
        level = next;
    }
    bytes
}

/// `text`'s blocks of prose: not code, HTML comments or link definitions.
fn blocks(text: &str) -> Vec<Block> {
    let code = |b: &Block| matches!(b.kind, Kind::Code { .. } | Kind::Html | Kind::Definitions | Kind::Break);
    markdown::read(text).blocks.into_iter().filter(|b| !code(b)).collect()
}

/// Each line of `text`'s prose, by its 1-based line number, with code spans
/// blanked: not fenced or indented code, HTML or link definitions.
fn prose(text: &str) -> Vec<(u32, String)> {
    let mut out = Vec::new();
    for block in blocks(text) {
        for (i, line) in block.text.split('\n').enumerate() {
            let at = block.lines.start.saturating_add(u32::try_from(i).unwrap_or(u32::MAX));
            out.push((at, without_code(line)));
        }
    }
    out
}

/// `text` with each code span's backticks and contents blanked to spaces, its
/// line breaks kept.
fn without_code(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut open: Option<usize> = None;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '`' {
            out.push(if open.is_some() && c != '\n' { ' ' } else { c });
            continue;
        }
        let mut run = 1;
        while chars.next_if_eq(&'`').is_some() {
            run += 1;
        }
        out.extend(std::iter::repeat_n(' ', run));
        open = match open {
            Some(n) if n == run => None,
            None => Some(run),
            other => other,
        };
    }
    out
}
