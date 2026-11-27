//! What a decision record says about other records, read from the Markdown
//! reader's blocks: the sentences that say it is superseded or that it
//! supersedes, and the records each names — by a link, a path in a code span,
//! or its number (`ADR-31` for `adr-0031-….md`).
use std::collections::BTreeMap;

use crate::checks::documents::{Decisions, Status};
use crate::lang::markdown::{Block, Document, Kind};

/// What a sentence claims.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Claim {
    /// Opens with a word of the superseded class, then `by`.
    SupersededBy,
    /// Says it supersedes something.
    Supersedes,
}

/// One sentence that makes a claim: where, as written, and what it names.
#[derive(Clone, Debug)]
pub(super) struct Said {
    pub claim: Claim,
    pub line: u32,
    pub text: String,
    pub names: Vec<String>,
}

/// Every record by its number, and the records' paths: what a reference
/// may resolve to.
pub(super) struct Index<'a> {
    pub paths: &'a [&'a str],
    pub numbers: &'a BTreeMap<u64, Vec<String>>,
}

/// Blocks a person reads as prose; code and HTML say nothing.
fn prose(block: &Block) -> bool {
    matches!(block.kind, Kind::Paragraph | Kind::Item { .. } | Kind::Quote | Kind::Heading { .. })
}

/// `plain` cut into sentences and lines, as byte ranges: at a newline, a
/// `;`, or a `.` that ends a word (`adr-0031.md` stays whole).
fn sentences(plain: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut chars = plain.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        let ends = c == '\n' || c == ';' || (c == '.' && chars.peek().is_none_or(|(_, n)| n.is_whitespace()));
        if ends {
            out.push((start, i));
            start = i + c.len_utf8();
        }
    }
    out.push((start, plain.len()));
    out
}

const SUPERSEDES: &[&str] = &["supersede", "supersedes", "superseding"];

fn claim_of(sentence: &str, decisions: &Decisions, quoted: bool) -> Option<Claim> {
    let opening = sentence.trim_start_matches(|c: char| !c.is_alphanumeric());
    let superseded_by = decisions.leading(opening).is_some_and(|(status, rest)| {
        status == Status::Superseded && rest.split(|c: char| !c.is_alphanumeric()).find(|w| !w.is_empty()) == Some("by")
    });
    // A code span that opens the sentence quotes the words; it does not say them.
    if superseded_by && !quoted {
        return Some(Claim::SupersededBy);
    }
    let lower = sentence.to_lowercase();
    lower.split(|c: char| !c.is_alphanumeric()).any(|w| SUPERSEDES.contains(&w)).then_some(Claim::Supersedes)
}

/// Whether the sentence opens with one of the block's code spans.
fn opens_with_code(sentence: &str, block: &Block) -> bool {
    let opening = sentence.trim_start_matches(|c: char| !c.is_alphanumeric() && c != '`');
    block.code.iter().any(|c| !c.text.trim().is_empty() && opening.starts_with(c.text.trim()))
}

/// What one block claims, sentence by sentence, with the records each names.
fn block_claims(block: &Block, from: &str, decisions: &Decisions, index: &Index) -> Vec<Said> {
    let plain = block.plain.as_str();
    let links = block.links.iter().filter(|l| !l.image).map(|l| (l.text.as_str(), path_names(from, &l.target)));
    let mut placed = place(plain, links);
    placed.extend(place(plain, block.code.iter().map(|c| (c.text.as_str(), code_names(from, &c.text)))));
    let mut out = Vec::new();
    for (start, end) in sentences(plain) {
        let Some(sentence) = plain.get(start..end) else { continue };
        let Some(claim) = claim_of(sentence, decisions, opens_with_code(sentence, block)) else { continue };
        let mut names: Vec<String> =
            placed.iter().filter(|(at, _)| (start..end).contains(at)).flat_map(|(_, n)| n.iter().cloned()).collect();
        names.extend(numbered(sentence, index));
        names.retain(|n| index.paths.contains(&n.as_str()) && n != from);
        names.sort();
        names.dedup();
        let text = sentence.trim().to_owned();
        out.push(Said { claim, line: block.lines.start, text, names });
    }
    out
}

/// Where each item's text sits in `plain`: the items are in document order,
/// so each is looked for after the one before.
fn place<'t>(plain: &str, items: impl Iterator<Item = (&'t str, Vec<String>)>) -> Vec<(usize, Vec<String>)> {
    let mut cursor = 0;
    let mut out = Vec::new();
    for (text, names) in items.filter(|(t, _)| !t.is_empty()) {
        let Some(at) = plain.get(cursor..).and_then(|rest| rest.find(text)).map(|i| cursor + i) else { continue };
        out.push((at, names));
        cursor = at;
    }
    out
}

/// Every claim a record makes, in document order.
pub(super) fn claims(doc: &Document, from: &str, decisions: &Decisions, index: &Index) -> Vec<Said> {
    doc.blocks.iter().filter(|b| prose(b)).flat_map(|b| block_claims(b, from, decisions, index)).collect()
}

/// Every record `doc` names anywhere: a link, a code span, a front-matter
/// value, or a number.
pub(super) fn named(doc: &Document, from: &str, index: &Index) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for block in doc.blocks.iter().filter(|b| prose(b)) {
        out.extend(block.links.iter().flat_map(|l| path_names(from, &l.target)));
        out.extend(block.code.iter().flat_map(|c| code_names(from, &c.text)));
        out.extend(numbered(&block.plain, index));
    }
    for field in doc.front_matter.iter().flat_map(|f| f.fields.iter()) {
        out.extend(field.value.split([',', '[', ']', ' ', '\n']).flat_map(|v| code_names(from, v)));
        out.extend(numbered(&field.value, index));
    }
    out.retain(|n| index.paths.contains(&n.as_str()));
    out
}

/// `ADR-31`, `RFC_0031`, `#31`: letters (or `#`), maybe a `-` or `_`, then
/// digits — the records with that number. A bare number or a date is not one.
fn numbered(text: &str, index: &Index) -> Vec<String> {
    let mut out = Vec::new();
    for token in text.split(|c: char| !(c.is_alphanumeric() || c == '-' || c == '_' || c == '#')) {
        let head = token.trim_end_matches(|c: char| c.is_ascii_digit());
        let digits = token.get(head.len()..).unwrap_or_default();
        let prefix = head.strip_suffix(['-', '_']).unwrap_or(head);
        let lettered = !prefix.is_empty() && (prefix == "#" || prefix.chars().all(char::is_alphabetic));
        let Some(n) = digits.parse::<u64>().ok().filter(|_| lettered) else { continue };
        out.extend(index.numbers.get(&n).into_iter().flatten().cloned());
    }
    out
}

/// A link's target as a repository path: relative to the record's folder, or
/// to the root with a leading `/`. A URL or a bare anchor names no file.
fn path_names(from: &str, target: &str) -> Vec<String> {
    let path = target.split(['#', '?']).next().unwrap_or_default().trim();
    if path.is_empty() || path.contains("://") || path.starts_with("mailto:") {
        return Vec::new();
    }
    match path.strip_prefix('/') {
        Some(rooted) => normal(rooted).into_iter().collect(),
        None => normal(&join(dir(from), path)).into_iter().collect(),
    }
}

/// A path in a code span: from the root, as code spans usually are, or from
/// the record's folder.
fn code_names(from: &str, text: &str) -> Vec<String> {
    let text = text.trim();
    if text.is_empty() || text.contains(char::is_whitespace) || text.contains("://") {
        return Vec::new();
    }
    [normal(text), normal(&join(dir(from), text))].into_iter().flatten().collect()
}

fn dir(rel: &str) -> &str {
    rel.rsplit_once('/').map_or("", |(d, _)| d)
}

fn join(dir: &str, path: &str) -> String {
    if dir.is_empty() { path.to_owned() } else { format!("{dir}/{path}") }
}

/// `a/./b/../c` → `a/c`; `None` when it climbs out of the root.
fn normal(path: &str) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            p => parts.push(p),
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}
