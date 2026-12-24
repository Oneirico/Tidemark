//! A file's code as tokens: the leaves of its syntax tree in source order,
//! comments left out, each as written. Nothing is renamed or abstracted, so a
//! shared run is text copied, not two functions that merely look alike: a
//! table of similar literals differs in its literals, and those are kept.
use crate::checks::context::SourceFile;
use crate::checks::shingles::fnv1a;
use crate::lang::Span;

/// One token: where it starts, and its text, hashed (stably, so a key may
/// be built from tokens).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Token {
    pub start: usize,
    pub hash: u64,
}

/// Every token of `file`, in source order; none when it did not parse.
pub fn tokens(file: &SourceFile) -> Vec<Token> {
    let parsed = file.parsed();
    let Some(tree) = parsed.tree.as_ref() else { return Vec::new() };
    let comments = &parsed.comments;
    let text = file.text.as_bytes();
    let mut out = Vec::new();
    let mut last_end = 0;
    let mut cursor = tree.walk();
    loop {
        let node = cursor.node();
        if node.child_count() == 0 {
            let (start, end) = (node.start_byte(), node.end_byte());
            // Text between two leaves that no node of its own holds (a
            // string's contents in some grammars) is code too: without it two
            // tables of different strings would read the same.
            if start > last_end && !in_comment(comments, last_end) {
                push(&mut out, text, last_end, start);
            }
            if !in_comment(comments, start) {
                push(&mut out, text, start, end);
            }
            last_end = last_end.max(end);
        }
        if cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return out;
            }
        }
    }
}

/// The text from `start` to `end`, trimmed, as a token if any is left.
fn push(out: &mut Vec<Token>, text: &[u8], start: usize, end: usize) {
    let Some(bytes) = text.get(start..end) else { return };
    let Some(first) = bytes.iter().position(|b| !b.is_ascii_whitespace()) else { return };
    let last = bytes.iter().rposition(|b| !b.is_ascii_whitespace()).unwrap_or(first);
    let Some(word) = bytes.get(first..=last) else { return };
    out.push(Token { start: start + first, hash: fnv1a(word) });
}

/// Whether byte `at` lies in one of `comments` (sorted, not overlapping).
fn in_comment(comments: &[Span], at: usize) -> bool {
    let i = comments.partition_point(|c| c.end_byte <= at);
    comments.get(i).is_some_and(|c| c.start_byte <= at)
}

/// The tokens that start within `span`.
pub fn within<'t>(tokens: &'t [Token], span: &Span) -> &'t [Token] {
    let from = tokens.partition_point(|t| t.start < span.start_byte);
    let to = tokens.partition_point(|t| t.start < span.end_byte);
    tokens.get(from..to).unwrap_or_default()
}
