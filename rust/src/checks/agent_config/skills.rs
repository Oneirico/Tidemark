//! What an instruction file allows and runs (#83): a skill's, sub-agent's or
//! command's front matter names the tools it may use unasked, `SKILL.md`'s
//! shell blocks are commands an agent is told to run, and the scripts a skill
//! bundles run on the developer's machine.
use std::collections::BTreeSet;

use super::read::Item;
use super::shell::{self, Dialect};
use crate::checks::decision_claims::commands::is_shell;
use crate::lang::markdown::{self, Kind};

/// The front-matter keys that list the tools an agent may use: `allowed-tools`
/// in a skill or a command, `tools` in a sub-agent.
const TOOL_KEYS: [&str; 2] = ["allowed-tools", "tools"];

const SKILL: &str = "SKILL.md";

/// What one instruction file asks to allow and to run. `skills` are the
/// folders of the run's `SKILL.md` files: a file under one that is not
/// Markdown is a script the skill bundles. Each comes with the 0-based row it
/// starts on: the same words may stand in the prose above it.
pub fn items(rel: &str, text: &str, skills: &BTreeSet<String>) -> Vec<(usize, Item)> {
    if is_document(rel) {
        return document(rel, text);
    }
    let bundled = skills.iter().any(|dir| rel.strip_prefix(dir.as_str()).is_some_and(|r| r.starts_with('/')));
    if !bundled {
        return Vec::new();
    }
    let mut out: Vec<(usize, Item)> =
        text.lines().enumerate().map(|(row, line)| (row, Item::Bundled(line.to_owned()))).collect();
    let wrapped = shell::dialect(rel, text).map(|dialect| shell::commands(text, dialect)).unwrap_or_default();
    out.extend(wrapped.into_iter().map(|command| (command.row(0), Item::Wrapped { command, first: 1, dir: None })));
    out
}

/// A shell block's commands, `first` its first line's number: each line one,
/// and each that runs over several, whose lines name no script by themselves.
fn block_items(text: &str, first: u32, dir: &str) -> Vec<(usize, Item)> {
    let start = row_of(first);
    let wrapped = shell::commands(text, Dialect::Posix);
    let within: BTreeSet<usize> = wrapped.iter().flat_map(|c| c.rows.iter().copied()).collect();
    let line = |(row, line): (usize, &str)| {
        let item = match within.contains(&row) {
            true => Item::Bundled(line.to_owned()),
            false => Item::Skill { text: line.to_owned(), dir: dir.to_owned() },
        };
        (start.saturating_add(row), item)
    };
    let mut out: Vec<(usize, Item)> = text.lines().enumerate().map(line).collect();
    out.extend(wrapped.into_iter().map(|command| {
        let row = start.saturating_add(command.row(0));
        (row, Item::Wrapped { command, first, dir: Some(dir.to_owned()) })
    }));
    out
}

/// The 0-based row of a line's number.
fn row_of(line: u32) -> usize {
    usize::try_from(line).unwrap_or(usize::MAX).saturating_sub(1)
}

/// The folders holding a `SKILL.md` among `rels`.
pub fn skill_dirs<'a>(rels: impl Iterator<Item = &'a str>) -> BTreeSet<String> {
    rels.filter_map(skill_dir).filter(|d| !d.is_empty()).map(str::to_owned).collect()
}

/// The folder of `rel` when it is a `SKILL.md`; empty at the root.
fn skill_dir(rel: &str) -> Option<&str> {
    if rel == SKILL {
        return Some("");
    }
    rel.strip_suffix(SKILL)?.strip_suffix('/')
}

fn is_document(rel: &str) -> bool {
    rel.ends_with(".md") || rel.ends_with(".mdc")
}

fn document(rel: &str, text: &str) -> Vec<(usize, Item)> {
    let doc = markdown::read(text);
    let fields = doc.front_matter.iter().flat_map(|f| f.fields.iter());
    let tools = fields.filter(|f| TOOL_KEYS.iter().any(|k| f.key.eq_ignore_ascii_case(k)));
    let allowed = tools.flat_map(|f| entries(&f.value).into_iter().map(|entry| (row_of(f.line), Item::Allow(entry))));
    let mut out: Vec<(usize, Item)> = allowed.collect();
    let Some(dir) = skill_dir(rel) else { return out };
    // A skill's commands name its scripts from its own folder, or from the
    // repository's root: a script is missing only when it is at neither.
    for block in doc.blocks.iter().filter(|b| matches!(b.kind, Kind::Code { .. }) && is_shell(b)) {
        out.extend(block_items(&block.text, block.lines.start.saturating_add(1), dir));
    }
    out
}

/// The entries of a tool list: `A, B(x, y)`, a YAML flow list `[A, B]`, or a
/// block list read as one `- A` per line. A comma inside parentheses is the
/// entry's own.
fn entries(value: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in value.lines() {
        let line = line.trim().trim_start_matches('-').trim();
        let line = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')).unwrap_or(line);
        let mut depth = 0usize;
        let mut start = 0usize;
        for (i, c) in line.char_indices() {
            match c {
                '(' => depth += 1,
                ')' => depth = depth.saturating_sub(1),
                ',' if depth == 0 => {
                    out.extend(entry(line.get(start..i).unwrap_or_default()));
                    start = i + 1;
                }
                _ => {}
            }
        }
        out.extend(entry(line.get(start..).unwrap_or_default()));
    }
    out
}

fn entry(text: &str) -> Option<String> {
    let text = text.trim().trim_matches(['"', '\'']).trim();
    (!text.is_empty()).then(|| text.to_owned())
}
