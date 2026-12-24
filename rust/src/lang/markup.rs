//! Where the `<style>` and `<script>` blocks of a page or component are. Not
//! an HTML parser: it knows what can hold the text `<style>` without being
//! one (a comment, a script, a string in an expression, an Astro file's own
//! script between `---` lines), and where a tag ends.
//!
//! Every reader here moves forwards only and keeps its place in a list, not
//! on the stack: one pass, whatever the text.
use std::ops::Range;

mod code;
mod vue;

use code::Reader;

/// What a file's markup may hold besides tags.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Markup {
    /// HTML: tags and comments.
    Page,
    /// `{…}` holds code, and that code may hold elements; a script of its own
    /// comes first, between `---` lines.
    Astro,
    /// `{…}` holds code.
    Svelte,
    /// Blocks at the top level only: what a `<template>` holds is not one.
    Vue,
}

impl Markup {
    /// The markup of a component with this extension, without its dot.
    pub(super) fn of(extension: &str) -> Option<Markup> {
        match extension {
            "astro" => Some(Markup::Astro),
            "svelte" => Some(Markup::Svelte),
            "vue" => Some(Markup::Vue),
            _ => None,
        }
    }
}

/// A `<style>` or `<script>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Block {
    pub script: bool,
    /// The `<` that opens it.
    pub open: usize,
    /// Between the tag's name and the end of its `>`.
    pub attributes: Range<usize>,
    /// To the `</` that closes it, or the end of the text, as a browser has it.
    pub body: Range<usize>,
}

/// Every block of `text`, in order.
pub(super) fn blocks(text: &str, markup: Markup) -> Vec<Block> {
    match markup {
        Markup::Page => page(text, 0),
        Markup::Vue => vue::blocks(text),
        Markup::Svelte => Reader::new(text, 0, false).blocks(),
        Markup::Astro => Reader::new(text, fence(text).map_or(0, |f| f.end + FENCE.len()), true).blocks(),
    }
}

/// The blocks at or after `from`, whatever braces hold.
fn page(text: &str, from: usize) -> Vec<Block> {
    let mut out = Vec::new();
    let mut at = Some(from);
    while let Some(open) = at.and_then(|at| next_tag(text, at)) {
        at = match special(text, open) {
            Special::None => Some(open + 1),
            Special::Skip(next) => next,
            Special::Block(block, next) => {
                out.push(block);
                next
            }
        };
    }
    out
}

fn next_tag(text: &str, at: usize) -> Option<usize> {
    text.get(at..)?.find('<').map(|i| at + i)
}

/// What the `<` at a place opens, and where to read on from: None when it is
/// never closed, so nothing after it can be a block.
enum Special {
    /// Any other tag, or no tag at all.
    None,
    /// A comment, or a block's tag that never ends.
    Skip(Option<usize>),
    Block(Block, Option<usize>),
}

fn special(text: &str, open: usize) -> Special {
    let rest = text.get(open..).unwrap_or_default();
    if let Some(inside) = rest.strip_prefix("<!--") {
        return Special::Skip(inside.find("-->").map(|i| open + 4 + i + 3));
    }
    let Some(name) = ["style", "script"].into_iter().find(|n| named(rest, 1, n)) else { return Special::None };
    let from = open + 1 + name.len();
    let attributes = text.get(from..).unwrap_or_default();
    let Some(end) = tag_end(attributes) else { return Special::Skip(None) };
    let start = from + end;
    let block = |body| Block { script: name == "script", open, attributes: from..start, body };
    // `<style src="./a.css" />`: a component's block that is elsewhere.
    if attributes.get(..end).is_some_and(|a| a.ends_with("/>")) {
        return Special::Block(block(start..start), Some(start));
    }
    let close = closing(text, start, name);
    Special::Block(block(start..close.unwrap_or(text.len())), close)
}

/// Whether `rest` has the tag name `name` at byte `from`, whole.
fn named(rest: &str, from: usize, name: &str) -> bool {
    let end = from + name.len();
    let same = rest.get(from..end).is_some_and(|n| n.eq_ignore_ascii_case(name));
    same && rest.get(end..).is_some_and(|r| r.starts_with(|c: char| c.is_ascii_whitespace() || c == '>' || c == '/'))
}

/// Just past the `>` that ends a tag: not one in a quoted value, or in an
/// expression (`define:vars={{ wide: a > b }}`).
fn tag_end(attributes: &str) -> Option<usize> {
    let mut quote = None;
    let mut braces = 0usize;
    for (i, c) in attributes.char_indices() {
        match (quote, c) {
            (Some(q), _) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'' | '`') => quote = Some(c),
            (None, '{') => braces += 1,
            (None, '}') => braces = braces.saturating_sub(1),
            (None, '>') if braces == 0 => return Some(i + 1),
            _ => {}
        }
    }
    None
}

/// Where `</name` is, at or after `from`.
fn closing(text: &str, from: usize, name: &str) -> Option<usize> {
    let rest = text.get(from..)?;
    rest.match_indices("</").find(|(i, _)| named(rest, i + 2, name)).map(|(i, _)| from + i)
}

const FENCE: &str = "---";

const BLANK: fn(char) -> bool = |c| c == '\u{feff}' || c.is_whitespace();

/// An Astro file's own script: what lies between a `---` at the top, below
/// comments at most, and the next line that starts with one.
pub(super) fn fence(text: &str) -> Option<Range<usize>> {
    let mut at = 0;
    loop {
        let rest = text.get(at..)?;
        at += rest.len() - rest.trim_start_matches(BLANK).len();
        match special(text, at) {
            Special::Skip(next) => at = next?,
            _ => break,
        }
    }
    let start = text.get(at..)?.starts_with(FENCE).then_some(at + FENCE.len())?;
    // A line of dashes in a template string is not the fence. Where no other
    // is found the script was misread (a quote in a regex): take the first.
    let end = Reader::new(text, start, false).fence().or_else(|| {
        let first = text.get(start..)?.find("\n---")?;
        Some(start + first + 1)
    })?;
    Some(start..end)
}

#[cfg(test)]
mod tests;
