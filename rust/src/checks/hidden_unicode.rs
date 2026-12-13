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
//! every source file and in the files agents load as instructions (the list
//! `doc-claims` and `agent-config` read too, #83) and their settings. The tree
//! answers one question only: inside a string literal a zero-width joiner is
//! usually an emoji, so `invisible` there is low. `bidi` and `tag` are high
//! everywhere — a comment is exactly where Trojan Source hides them.
//!
//! `--accept-new` does not record a high one (`no_accept`): a hidden character
//! is cleared by removing it, or by a waiver on its line saying why it is there.
use serde_json::{Map, Value};

use super::context::{Ctx, SourceFile};
use super::fields::list;
use super::finding::{Finding, Severity};
use super::instructions;
use super::{Check, Output};
use crate::lang::text::literals;

pub struct HiddenUnicode;

const ID: &str = "hidden-unicode";

impl Check for HiddenUnicode {
    fn id(&self) -> &'static str {
        ID
    }
    fn title(&self) -> &'static str {
        "No hidden characters in code or agent instructions"
    }
    fn description(&self) -> &'static str {
        "Bidirectional overrides, Unicode tag characters and zero-width characters — in source and in agent instruction files."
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
        let mut out: Vec<Finding> = ctx.files.iter().flat_map(scan_source).collect();
        for (rel, text) in instructions::read(ctx, &globs) {
            out.extend(scan(&rel, &text, &[]));
        }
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

fn scan_source(file: &SourceFile) -> Vec<Finding> {
    // Most files hold none of these: the tree is walked only for one that does.
    if !file.text.chars().any(|c| Kind::of(c).is_some()) {
        return Vec::new();
    }
    let parsed = file.parsed();
    let mut strings = match (file.pack.caps.text, parsed.tree.as_ref()) {
        (Some(cap), Some(tree)) => literals(cap, tree, &file.text),
        _ => Vec::new(),
    };
    // A docstring is prose, as a comment is: the pack lists it with the comments.
    strings.retain(|(from, to)| !parsed.comments.iter().any(|c| c.start_byte <= *from && *to <= c.end_byte));
    scan(&file.rel, &file.text, &strings)
}

fn hex(cp: u32) -> String {
    format!("U+{cp:04X}")
}

/// Every hidden character in `text`; `strings` are the byte ranges of its
/// string literals' contents.
fn scan(rel: &str, text: &str, strings: &[(usize, usize)]) -> Vec<Finding> {
    let mut out = Vec::new();
    let mut line_start = 0usize;
    for (i, line) in text.split('\n').enumerate() {
        // Columns count UTF-16 units, as editors do.
        let mut col = 0usize;
        for (at, c) in line.char_indices() {
            let byte = line_start + at;
            match Kind::of(c) {
                // A byte-order mark opening the file is an encoding marker, not hidden text.
                Some(Kind::Invisible) if byte == 0 && c == '\u{feff}' => {}
                Some(kind) => {
                    let quoted = strings.iter().any(|(from, to)| *from <= byte && byte < *to);
                    out.push(finding(rel, i, col, c, kind, quoted));
                }
                None => {}
            }
            col += c.len_utf16();
        }
        line_start += line.len() + 1;
    }
    out
}

fn finding(rel: &str, row: usize, col: usize, c: char, kind: Kind, quoted: bool) -> Finding {
    let cp = u32::from(c);
    let severity = if quoted && kind == Kind::Invisible { Severity::Low } else { kind.severity() };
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
