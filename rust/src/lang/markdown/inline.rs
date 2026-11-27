//! Inside a block of prose: links (inline, reference, autolinks, images), code
//! spans, and the plain text left when the markup is removed.
use std::collections::BTreeMap;

use super::pairs::{self, BracketPairs, CodePairs};
use super::{Code, Link};

/// How far a link's destination, title or reference label, or an autolink,
/// is looked for. Brackets and backticks are paired in one pass; these
/// bounds keep the rest linear too. No URL a person writes is this long.
pub(super) const REACH: usize = 2048;

/// Reference definitions: normalised label → target.
pub(super) type Defs = BTreeMap<String, String>;

#[derive(Default)]
pub(super) struct Inline {
    pub links: Vec<Link>,
    pub code: Vec<Code>,
    pub plain: String,
}

/// A reference label as CommonMark compares them: case and runs of space ignored.
pub(super) fn normalise(label: &str) -> String {
    label.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// `[label]: target "title"` — the label and target, when `line` is a definition.
pub(super) fn definition(line: &str) -> Option<(String, String)> {
    let rest = line.trim_start().strip_prefix('[')?;
    let (label, after) = rest.split_once("]:")?;
    if label.trim().is_empty() || label.contains(['[', ']']) {
        return None;
    }
    let after = after.trim_start();
    let target = match after.strip_prefix('<') {
        Some(inside) => inside.split_once('>')?.0,
        None => after.split_whitespace().next()?,
    };
    Some((normalise(label), target.to_owned()))
}

/// `text` without its markup: what a reader reads.
pub fn plain(text: &str) -> String {
    scan(text, 1, &Defs::new()).plain
}

struct Scan<'a> {
    text: &'a str,
    bytes: &'a [u8],
    /// Byte offsets of each `\n`, for the line of an offset.
    newlines: Vec<usize>,
    first_line: u32,
    defs: &'a Defs,
    code: CodePairs,
    brackets: BracketPairs,
    /// The next `>` at or after the last one looked for: autolinks stay linear.
    next_gt: Option<usize>,
    out: Inline,
}

pub(super) fn scan(text: &str, first_line: u32, defs: &Defs) -> Inline {
    let newlines = text.match_indices('\n').map(|(i, _)| i).collect();
    let bytes = text.as_bytes();
    let code = pairs::code(bytes);
    let brackets = pairs::brackets(bytes, &code);
    let out = Inline::default();
    let mut s = Scan { text, bytes, newlines, first_line, defs, code, brackets, next_gt: None, out };
    s.walk(0, text.len());
    s.out
}

fn is_word(byte: Option<u8>) -> bool {
    // A byte of a multi-byte character is part of a word.
    byte.is_some_and(|b| b.is_ascii_alphanumeric() || b >= 0x80)
}

impl<'a> Scan<'a> {
    fn line(&self, at: usize) -> u32 {
        let n = self.newlines.partition_point(|&nl| nl < at);
        self.first_line.saturating_add(u32::try_from(n).unwrap_or(u32::MAX))
    }

    fn get(&self, at: usize) -> Option<u8> {
        self.bytes.get(at).copied()
    }

    fn slice(&self, from: usize, to: usize) -> &'a str {
        self.text.get(from..to).unwrap_or_default()
    }

    fn walk(&mut self, from: usize, to: usize) {
        let mut i = from;
        while i < to {
            i = match self.get(i) {
                Some(b'\\') if self.get(i + 1).is_some_and(|b| b.is_ascii_punctuation()) => {
                    let escaped = self.slice(i + 1, i + 2).to_owned();
                    self.out.plain.push_str(&escaped);
                    i + 2
                }
                Some(b'`') => self.code_span(i, to),
                Some(b'!') if self.get(i + 1) == Some(b'[') => self.link(i + 1, to, true).unwrap_or_else(|| {
                    self.out.plain.push('!');
                    i + 1
                }),
                Some(b'[') => self.link(i, to, false).unwrap_or_else(|| {
                    self.out.plain.push('[');
                    i + 1
                }),
                Some(b'<') => self.angle(i, to),
                Some(b'*') => i + 1,
                // `_` is emphasis at a word's edge, and part of `snake_case` inside one.
                Some(b'_') if !is_word(i.checked_sub(1).and_then(|p| self.get(p))) || !is_word(self.get(i + 1)) => {
                    i + 1
                }
                _ => {
                    let ch = self.text.get(i..).and_then(|s| s.chars().next());
                    let width = ch.map_or(1, char::len_utf8);
                    self.out.plain.push_str(self.text.get(i..i + width).unwrap_or_default());
                    i + width
                }
            };
        }
    }

    fn run(&self, at: usize, byte: u8) -> usize {
        self.bytes.get(at..).unwrap_or_default().iter().take_while(|&&b| b == byte).count()
    }

    fn code_span(&mut self, at: usize, to: usize) -> usize {
        let n = self.run(at, b'`');
        let Some(&(close, _)) = self.code.get(&at).filter(|(close, _)| *close < to) else {
            self.out.plain.push_str(self.slice(at, at + n));
            return at + n;
        };
        let raw = self.slice(at + n, close).replace('\n', " ");
        // One space each side is padding, so `` ` `x` ` `` can hold a backtick.
        let inner = match raw.strip_prefix(' ').and_then(|r| r.strip_suffix(' ')) {
            Some(r) if !raw.trim().is_empty() => r.to_owned(),
            _ => raw,
        };
        self.out.plain.push_str(&inner);
        self.out.code.push(Code { text: inner, line: self.line(at) });
        close + n
    }

    /// A link (or image) whose text opens at `open`: where it ends, when it is one.
    fn link(&mut self, open: usize, to: usize, image: bool) -> Option<usize> {
        let close = self.brackets.get(&open).copied().filter(|&c| c < to)?;
        let label = self.slice(open + 1, close).to_owned();
        let (target, end) = match self.get(close + 1) {
            Some(b'(') => self.destination(close + 1, to)?,
            Some(b'[') => {
                let rest = self.slice(close + 2, to.min(close + 2 + REACH));
                let len = rest.find(']')?;
                let name = rest.get(..len).unwrap_or_default();
                let key = if name.trim().is_empty() { &label } else { name };
                (self.defs.get(&normalise(key))?.clone(), close + 2 + len + 1)
            }
            _ => (self.defs.get(&normalise(&label))?.clone(), close + 1),
        };
        let at = self.out.links.len();
        let start = self.out.plain.len();
        self.walk(open + 1, close);
        let text = self.out.plain.get(start..).unwrap_or_default().to_owned();
        let line = self.line(open);
        self.out.links.insert(at, Link { text, target, line, image });
        Some(end)
    }

    /// `(dest "title")` opening at `paren`: the destination and where it ends.
    fn destination(&self, paren: usize, to: usize) -> Option<(String, usize)> {
        let to = to.min(paren.saturating_add(REACH));
        let skip_space = |mut i: usize| {
            while self.get(i).is_some_and(|b| b.is_ascii_whitespace()) && i < to {
                i += 1;
            }
            i
        };
        let (start, dest_end, mut i) = self.dest_bounds(skip_space(paren + 1), to)?;
        let dest = self.slice(start, dest_end).to_owned();
        i = skip_space(i);
        if let Some(q) = self.get(i).filter(|b| matches!(b, b'"' | b'\'' | b'(')) {
            let close = if q == b'(' { ')' } else { char::from(q) };
            i = skip_space(i + 1 + self.slice(i + 1, to).find(close)? + 1);
        }
        (self.get(i) == Some(b')') && i < to).then_some((dest, i + 1))
    }

    /// A destination starting at `i`: its first byte, its end, and where
    /// reading goes on. `<…>`, or a run without spaces and with balanced `()`.
    fn dest_bounds(&self, mut i: usize, to: usize) -> Option<(usize, usize, usize)> {
        if self.get(i) == Some(b'<') {
            let end = i + 1 + self.slice(i + 1, to).find(['>', '\n'])?;
            return Some((i + 1, end, end + 1));
        }
        let start = i;
        let mut depth = 0usize;
        while let Some(b) = self.get(i).filter(|_| i < to) {
            match b {
                b'\\' => i += 1,
                b'(' => depth += 1,
                b')' if depth == 0 => break,
                b')' => depth -= 1,
                _ if b.is_ascii_whitespace() => break,
                _ => {}
            }
            i += 1;
        }
        Some((start, i, i))
    }

    /// `<https://…>` is a link; `<tag …>` is markup; anything else is a `<`.
    fn angle(&mut self, at: usize, to: usize) -> usize {
        if self.next_gt.is_none_or(|gt| gt < at) {
            self.next_gt = self.slice(at, self.text.len()).find('>').map(|p| at + p).or(Some(usize::MAX));
        }
        let gt = self.next_gt.unwrap_or(usize::MAX);
        let Some(len) = gt.checked_sub(at + 1).filter(|&len| gt < to && len <= REACH) else {
            self.out.plain.push('<');
            return at + 1;
        };
        let inside = self.slice(at + 1, gt);
        let scheme = inside.split_once(':').is_some_and(|(s, _)| {
            (2..=32).contains(&s.len())
                && s.starts_with(|c: char| c.is_ascii_alphabetic())
                && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'))
        });
        let email = inside.contains('@') && inside.contains('.');
        let plain_link = !inside.contains([' ', '<', '\n']) && (scheme || email);
        if plain_link {
            self.out.plain.push_str(inside);
            self.out.links.push(Link {
                text: inside.to_owned(),
                target: inside.to_owned(),
                line: self.line(at),
                image: false,
            });
            return at + 1 + len + 1;
        }
        if inside.starts_with(|c: char| c.is_ascii_alphabetic() || matches!(c, '/' | '!' | '?')) {
            return at + 1 + len + 1;
        }
        self.out.plain.push('<');
        at + 1
    }
}
