//! The declarations of one run of CSS: a scan that knows comments, strings,
//! `url(…)`, brackets and blocks, which is all that tells a declaration from
//! a selector (`a:hover {`) and from what a string says.
use std::ops::Range;

use super::{Declaration, Sheet, newlines};
use crate::lang::Span;

/// At-rules whose block describes something other than an element's style: a
/// font, a page, a registered property and its initial value. `var()` does
/// not work in most of them, so there is no token a value could come from.
const DESCRIPTORS: &[&str] =
    &["font-face", "font-feature-values", "font-palette-values", "counter-style", "color-profile", "page", "property"];

/// Adds what `text` declares in `range`, whose first line is `row`.
pub(super) fn read(text: &str, range: Range<usize>, row: usize, sheet: &mut Sheet) {
    let text = text.get(..range.end).unwrap_or(text);
    let mut scan = Scan {
        text,
        at: range.start,
        row,
        blocks: Vec::new(),
        statement: String::new(),
        begun: None,
        parens: 0,
        braces: 0,
        sheet,
    };
    while scan.step() {}
    // A last declaration in a block the file never closes: a browser reads it.
    scan.declare();
}

struct Scan<'t, 's> {
    text: &'t str,
    at: usize,
    row: usize,
    /// Each open block: whether it holds descriptors, or is inside one that does.
    blocks: Vec<bool>,
    /// What was read since the last `;`, `{` or `}`, cleaned.
    statement: String,
    /// The row the statement begins on.
    begun: Option<usize>,
    /// Open `(` and `[` in the statement: a `;` inside them ends nothing.
    parens: usize,
    /// Open `{` in a custom property's value, which may hold blocks of its own.
    braces: usize,
    sheet: &'s mut Sheet,
}

impl Scan<'_, '_> {
    /// Reads one character, or one comment, string or `url(…)`; false at the end.
    fn step(&mut self) -> bool {
        let rest = self.text.get(self.at..).unwrap_or_default();
        let Some(c) = rest.chars().next() else { return false };
        match c {
            '/' if rest.starts_with("/*") => {
                let len = rest.get(2..).and_then(|r| r.find("*/")).map_or(rest.len(), |i| i + 4);
                let (start_byte, start_line) = (self.at, self.row);
                self.take(len, " ");
                self.sheet.comments.push(Span { start_byte, end_byte: self.at, start_line, end_line: self.row });
            }
            '"' | '\'' => self.take(string(rest, c), "\"\""),
            // An escape is one character of a name: `.p-\[8px\]`, `.sm\:p`.
            '\\' => {
                let len = 1 + rest.chars().nth(1).map_or(0, char::len_utf8);
                self.take(len, rest.get(..len).unwrap_or_default());
            }
            '(' if self.after_url() && !quoted(rest) => self.take(url(rest), "()"),
            '(' | '[' | ')' | ']' => self.bracket(c),
            '{' => self.open(c),
            '}' => self.close(c),
            ';' if self.parens == 0 && self.braces == 0 => {
                self.declare();
                self.end(c);
            }
            _ => self.keep(c),
        }
        true
    }

    fn bracket(&mut self, c: char) {
        self.parens = if matches!(c, '(' | '[') { self.parens + 1 } else { self.parens.saturating_sub(1) };
        self.keep(c);
    }

    fn open(&mut self, c: char) {
        if self.braces > 0 || self.in_custom_property() {
            self.braces += 1;
            return self.keep(c);
        }
        let inside = self.blocks.last().copied().unwrap_or(false);
        self.blocks.push(inside || describes(&self.statement));
        self.end(c);
    }

    fn close(&mut self, c: char) {
        if self.braces > 0 {
            self.braces -= 1;
            return self.keep(c);
        }
        self.declare();
        self.blocks.pop();
        self.end(c);
    }

    /// Moves past `len` bytes, which read as `shown` in the statement.
    fn take(&mut self, len: usize, shown: &str) {
        if self.begun.is_none() && !shown.trim().is_empty() {
            self.begun = Some(self.row);
        }
        if self.begun.is_some() {
            self.statement.push_str(shown);
        }
        self.row += newlines(self.text.get(self.at..self.at + len).unwrap_or_default());
        self.at += len;
    }

    fn keep(&mut self, c: char) {
        self.take(c.len_utf8(), c.encode_utf8(&mut [0; 4]));
    }

    /// Past the `;` or brace `c` that ended the statement.
    fn end(&mut self, c: char) {
        self.statement.clear();
        self.begun = None;
        (self.parens, self.braces) = (0, 0);
        self.at += c.len_utf8();
    }

    fn after_url(&self) -> bool {
        let start = self.statement.len().saturating_sub(3);
        self.statement.get(start..).is_some_and(|s| s.eq_ignore_ascii_case("url"))
    }

    fn in_custom_property(&self) -> bool {
        self.statement.starts_with("--") && self.statement.contains(':')
    }

    /// Records the statement if it is a declaration in a rule.
    fn declare(&mut self) {
        let (Some(row), Some(false)) = (self.begun, self.blocks.last()) else { return };
        let Some((name, value)) = self.statement.split_once(':') else { return };
        let name = name.trim();
        // `*zoom`, `$size`, `@size`, a template's `{%`: not a property of CSS.
        let word = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
        if name.is_empty() || !name.chars().all(word) {
            return;
        }
        let property = if name.starts_with("--") { name.to_owned() } else { name.to_ascii_lowercase() };
        let value = value.split_whitespace().collect::<Vec<_>>().join(" ");
        self.sheet.declarations.push(Declaration { property, value: unforced(&value).to_owned(), row });
    }
}

/// `value` without its `!important`.
fn unforced(value: &str) -> &str {
    match value.rsplit_once('!') {
        Some((before, word)) if word.trim().eq_ignore_ascii_case("important") => before.trim_end(),
        _ => value,
    }
}

/// `@font-face`, `@page :first`: whether the block this opens holds descriptors.
fn describes(prelude: &str) -> bool {
    let Some(rule) = prelude.strip_prefix('@') else { return false };
    let name = rule.split(|c: char| !c.is_ascii_alphanumeric() && c != '-').next().unwrap_or_default();
    DESCRIPTORS.iter().any(|d| d.eq_ignore_ascii_case(name))
}

/// The length of the string `rest` opens with. One not closed on its line
/// ends there, as a browser has it, so a stray quote does not hide the file.
fn string(rest: &str, quote: char) -> usize {
    let mut escaped = false;
    for (i, c) in rest.char_indices().skip(1) {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '\n' => return i,
            _ if c == quote => return i + 1,
            _ => {}
        }
    }
    rest.len()
}

/// Whether `(` is followed by a string: `url("a.png")` is read as any call is.
fn quoted(rest: &str) -> bool {
    rest.get(1..).is_some_and(|r| r.trim_start().starts_with(['"', '\'']))
}

/// The length of `(…)` after `url`, whose contents are raw: `;`, `#` and `/*` too.
fn url(rest: &str) -> usize {
    let mut escaped = false;
    for (i, c) in rest.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            ')' => return i + 1,
            _ => {}
        }
    }
    rest.len()
}
