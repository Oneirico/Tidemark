//! `hidden-unicode`: characters that make a file read differently from what it
//! is (#19).
//!
//! - `bidi`: U+202A–U+202E, U+2066–U+2069 — Trojan Source (CVE-2021-42574):
//!   code that displays one way and compiles another;
//! - `tag`: U+E0000–U+E007F — invisible, and a known carrier of hidden
//!   instructions to language models;
//! - `invisible`: zero-width and formatting characters (U+200B–U+200D,
//!   U+2060, U+180E, a BOM anywhere but the start) — text a reviewer cannot
//!   see in a file an agent reads as instructions.
//!
//! What is about text stays text (ADR-0003 §2.2): this reads characters, in
//! three places (#154).
//!
//! - **Code**: every source file. The tree answers one question only: inside a
//!   string literal an invisible character is mostly typography, so `invisible`
//!   there is low.
//! - **What an agent is told**: the files agents load as instructions (the list
//!   `doc-claims` and `agent-config` read too, #83) and their settings.
//! - **Every other text file**, and a component's markup: a workflow, a
//!   manifest, a stylesheet, a translation, a language no pack reads. Any text
//!   file, not a list of names: a list is what an attacker reads first, and
//!   what a file is called does not say who runs it. `invisible` is low.
//!
//! `bidi` and `tag` are high everywhere — a comment is exactly where Trojan
//! Source hides them. A character its writing needs is not hidden
//! (`writing.rs`): the joiner in an emoji, a Persian non-joiner. Except in
//! code itself, outside comments and strings: two names that look alike and
//! differ by one are what this is for.
//!
//! `--accept-new` does not record a high one (`no_accept`): a hidden character
//! is cleared by removing it, or by a waiver on its line saying why it is there.
use std::borrow::Cow;
use std::collections::BTreeSet;

use serde_json::{Map, Value};

use super::context::{Ctx, SourceFile};
use super::fields::list;
use super::finding::{Finding, Severity};
use super::machine_written::{by_program, generated};
use super::reading::read_text;
use super::{Check, Output, instructions, parallel};
use crate::lang::text::literals;

mod spans;
mod writing;

pub struct HiddenUnicode;

const ID: &str = "hidden-unicode";

impl Check for HiddenUnicode {
    fn id(&self) -> &'static str {
        ID
    }
    fn title(&self) -> &'static str {
        "No hidden characters in code, agent instructions or any other text file"
    }
    fn description(&self) -> &'static str {
        "Bidirectional overrides, Unicode tag characters and zero-width characters — in source, in agent instruction files and in every other text file."
    }
    fn reads(&self) -> super::Reads {
        super::Reads::Code(&[])
    }
    fn per_file(&self) -> bool {
        true
    }
    fn validate(&self, settings: &Map<String, Value>) -> Result<(), String> {
        for (key, value) in settings {
            if key != "instructionFiles" {
                return Err(format!("{key}: unknown setting"));
            }
            if !value.as_array().is_some_and(|l| l.iter().all(Value::is_string)) {
                return Err("instructionFiles: expected an array of globs".into());
            }
        }
        Ok(())
    }
    fn settings(&self) -> serde_json::Value {
        serde_json::json!({
            "instructionFiles": list("Globs of non-source files agents load as instructions or settings. Replaces the default list: the instruction files every agent check reads (AGENTS.md, CLAUDE.md, .claude/skills/**, .claude/agents, .claude/commands, …) and the agent settings files."),
        })
    }
    fn run(&self, ctx: &Ctx, settings: &Map<String, Value>) -> Vec<Output> {
        let default: Vec<&str> = instructions::FILES.iter().chain(&instructions::SETTINGS).copied().collect();
        let globs = instructions::globs(settings, "instructionFiles", &default);
        let sources: Vec<&SourceFile> = ctx.files.iter().collect();
        let mut out: Vec<Finding> = ctx.each(&sources, scan_source).into_iter().flatten().collect();
        let mut told = BTreeSet::new();
        for (rel, text) in instructions::read(ctx, &globs) {
            out.extend(scan(&rel, &text, |_| Place::Told));
            told.insert(rel);
        }
        let rest: Vec<&String> =
            ctx.others.iter().filter(|rel| !told.contains(*rel) && !by_program(rel) && !is_mark(rel)).collect();
        out.extend(parallel::map(&rest, 16, ctx.workers, |rel| scan_shown(ctx, rel)).into_iter().flatten());
        out.into_iter().map(Output::Finding).collect()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Bidi,
    Tag,
    Invisible,
}

impl Kind {
    fn of(c: char) -> Option<Kind> {
        match u32::from(c) {
            0x202a..=0x202e | 0x2066..=0x2069 => Some(Kind::Bidi),
            0xe0000..=0xe007f => Some(Kind::Tag),
            0x200b..=0x200d | 0x2060 | 0x180e | 0xfeff => Some(Kind::Invisible),
            _ => None,
        }
    }
    fn name(self) -> &'static str {
        match self {
            Kind::Bidi => "bidi",
            Kind::Tag => "tag",
            Kind::Invisible => "invisible",
        }
    }
    fn severity(self) -> Severity {
        match self {
            Kind::Bidi | Kind::Tag => Severity::High,
            Kind::Invisible => Severity::Medium,
        }
    }
}

/// Where a character is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    /// Neither a string nor a comment, or in one of a tree with errors.
    Code,
    Comment,
    /// A string literal of code.
    Quoted,
    /// A string of a tree with errors, or a name in one: `${name}`.
    QuotedCode,
    /// A file an agent loads.
    Told,
    /// Text no pack reads: a data file, a page, a component's markup.
    Shown,
}

/// Whether `text` may hold a hidden character: most files do not, and this
/// reads bytes. Each begins with one of these in UTF-8.
fn suspect(text: &str) -> bool {
    text.bytes().any(|b| matches!(b, 0xe1 | 0xe2 | 0xef | 0xf3)) && text.chars().any(|c| Kind::of(c).is_some())
}

/// Tidemark's own mark quotes what its findings are about.
fn is_mark(rel: &str) -> bool {
    rel == ".tidemark/baseline.json"
}

fn scan_source(file: &SourceFile) -> Vec<Finding> {
    let text = file.written();
    // The tree is walked only for a file that holds one.
    if !suspect(text) {
        return Vec::new();
    }
    let parsed = file.parsed();
    let mut strings = match (file.pack.caps.text, parsed.tree.as_ref()) {
        (Some(cap), Some(tree)) => literals(cap, tree, &file.text),
        _ => Vec::new(),
    };
    // A docstring is prose, as a comment is: the pack lists it with the comments.
    let comment = |at: usize| {
        let next = parsed.comments.partition_point(|c| c.start_byte <= at);
        next.checked_sub(1).and_then(|i| parsed.comments.get(i)).is_some_and(|c| at < c.end_byte)
    };
    strings.retain(|(from, to)| !parsed.comments.iter().any(|c| c.start_byte <= *from && *to <= c.end_byte));
    // A tree with errors is a guess: what it calls a string may be code.
    let sound = parsed.issues.is_empty() && parsed.tree.is_some();
    let name = |at: usize| {
        let node = parsed.tree.as_ref().and_then(|t| t.root_node().descendant_for_byte_range(at, at + 1));
        node.is_some_and(|n| n.kind().contains("identifier"))
    };
    scan(&file.rel, text, |at| {
        // A component's markup is blank in `text`, a byte for a byte.
        if file.text.as_bytes().get(at) != text.as_bytes().get(at) {
            Place::Shown
        } else if strings.iter().any(|(from, to)| *from <= at && at < *to) {
            if sound && !name(at) { Place::Quoted } else { Place::QuotedCode }
        } else if sound && comment(at) {
            Place::Comment
        } else {
            Place::Code
        }
    })
}

/// A file no pack reads and no agent loads, from what the run already holds
/// of it, else from the disk.
fn scan_shown(ctx: &Ctx, rel: &str) -> Vec<Finding> {
    let sheet = || {
        let at = ctx.stylesheets.binary_search_by(|s| s.rel.as_str().cmp(rel)).ok()?;
        ctx.stylesheets.get(at).map(|s| s.text.as_str())
    };
    let held = ctx.markdown_at(rel).map(|d| d.text.as_str()).or_else(sheet);
    let Some(text) = held.map(Cow::Borrowed).or_else(|| read_text(ctx.root, rel).map(Cow::Owned)) else {
        return Vec::new();
    };
    if !suspect(&text) {
        return Vec::new();
    }
    let mut out = scan(rel, &text, |_| Place::Shown);
    // What a generator wrote is its typography. Anyone can write "do not
    // edit" on a file, so that excuses nothing that is high.
    if generated(text.lines()) {
        out.retain(|f| f.no_accept);
    }
    out
}

fn hex(cp: u32) -> String {
    format!("U+{cp:04X}")
}

/// Every hidden character in `text`, given what is at each byte.
fn scan(rel: &str, text: &str, place: impl Fn(usize) -> Place) -> Vec<Finding> {
    let mut out = Vec::new();
    let mut line_start = 0usize;
    let mut rtl = None;
    for (i, line) in text.split('\n').enumerate() {
        // Columns count UTF-16 units, as editors do.
        let mut col = 0usize;
        let mut placing = None;
        for (at, c) in line.char_indices() {
            let byte = line_start + at;
            if let Some(kind) = Kind::of(c) {
                let place = place(byte);
                let written = match (kind, place) {
                    // A byte-order mark opening the file is an encoding marker, not hidden text.
                    (Kind::Invisible, _) if byte == 0 && c == '\u{feff}' => true,
                    (Kind::Invisible | Kind::Tag, Place::Code | Place::QuotedCode) => false,
                    (Kind::Invisible, Place::Told) => writing::needs(text, byte, c, writing::STRICT),
                    (Kind::Invisible, _) => writing::needs(text, byte, c, writing::LOOSE),
                    (Kind::Tag, _) => writing::in_flag(text, byte),
                    (Kind::Bidi, Place::Shown) => {
                        *rtl.get_or_insert_with(|| writing::right_to_left(text))
                            && placing.get_or_insert_with(|| spans::placing(line)).contains(&at)
                    }
                    (Kind::Bidi, _) => false,
                };
                if !written {
                    out.push(finding(rel, i, col, c, kind, place));
                }
            }
            col += c.len_utf16();
        }
        line_start += line.len() + 1;
    }
    out
}

fn finding(rel: &str, row: usize, col: usize, c: char, kind: Kind, place: Place) -> Finding {
    let cp = u32::from(c);
    let quoted = matches!(place, Place::Quoted | Place::QuotedCode);
    let quiet = quoted || place == Place::Shown;
    let severity = if quiet && kind == Kind::Invisible { Severity::Low } else { kind.severity() };
    let what = if kind == Kind::Bidi {
        "text may display differently from how it runs"
    } else {
        "invisible to a reviewer, visible to a parser or a model"
    };
    // A sanitiser legitimately names these characters — as escapes. Written
    // literally they still reorder what a reviewer sees around them.
    let fix = if quoted {
        let escape = if cp <= 0xffff { format!("\\u{cp:04X}") } else { format!("\\u{{{cp:X}}}") };
        format!(" — if it is meant, write it as an escape ({escape})")
    } else {
        String::new()
    };
    let message = format!("{} ({}) at column {}: {what}{fix}", hex(cp), kind.name(), col + 1);
    let line = u32::try_from(row + 1).unwrap_or(u32::MAX);
    let key = format!("{}|{}", kind.name(), hex(cp));
    let mut f = Finding::new(ID, kind.name(), severity, rel, line, &key, &message);
    f.no_accept = kind.severity() == Severity::High;
    f
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_evasions;
