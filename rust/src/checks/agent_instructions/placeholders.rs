//! A template's placeholder left in: what a generator wrote for a person to
//! replace, still there.

use crate::checks::wrapped;
use crate::lang::markdown::Block;

pub struct Placeholder {
    /// As written: the key's body.
    pub text: String,
    pub line: u32,
}

/// Words that stand for content not yet written.
const MARKERS: [&str; 2] = ["TODO", "TBD"];

/// The placeholders of `text`'s prose, in order.
pub fn of(text: &str) -> Vec<Placeholder> {
    let mut out = Vec::new();
    for (line, prose) in super::prose(text) {
        out.extend(bracketed(&prose).into_iter().map(|(_, text)| Placeholder { text, line }));
        out.extend(marker(&prose).map(|text| Placeholder { text, line }));
    }
    out.extend(super::blocks(text).iter().flat_map(wrapped_over_lines));
    out.sort_by_key(|p| p.line);
    out
}

/// The bracketed placeholders a line break falls inside: at the line each opens on.
fn wrapped_over_lines(block: &Block) -> Vec<Placeholder> {
    let prose = super::without_code(&block.text);
    let broken = |at: usize, len: usize| prose.get(at..at + len).is_some_and(|written| written.contains('\n'));
    bracketed(&wrapped::flowed(&prose))
        .into_iter()
        .filter(|(at, text)| broken(*at, text.len()))
        .map(|(at, text)| Placeholder {
            text: text.split_whitespace().collect::<Vec<_>>().join(" "),
            line: wrapped::line_at(&prose, at, block.lines.start),
        })
        .collect()
}

/// `<project name>`, and where in `line` it opens: prose between angle brackets. Not an HTML tag (`<br>`,
/// `<a href="x">`), an autolink (`<https://x>`) or a type (`Vec<T>`): those
/// have no space between words, or have `=`, `:`, `/` or quotes.
fn bracketed(line: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut rest = line;
    let mut at = 0;
    while let Some(open) = rest.find('<') {
        let after = rest.get(open + 1..).unwrap_or_default();
        let Some(close) = after.find(['>', '<']) else { break };
        let inner = after.get(..close).unwrap_or_default();
        let prose = inner.starts_with(|c: char| c.is_alphabetic())
            && inner.contains(' ')
            && !inner.ends_with(' ')
            && inner.len() <= 80
            && inner
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | ',' | '.' | '\'' | '(' | ')'));
        if prose && after.get(close..).is_some_and(|a| a.starts_with('>')) {
            out.push((at + open, format!("<{inner}>")));
        }
        at += open + 1 + close;
        rest = after.get(close..).unwrap_or_default();
    }
    out
}

/// `TODO`, `TBD`, `TODO: describe the stack` standing alone as a line's
/// content; not `Leave no TODO comments`.
fn marker(line: &str) -> Option<String> {
    let content = line.trim().trim_start_matches(['*', '_', '[', '(']).trim_start();
    let word = MARKERS.iter().find(|m| content.starts_with(**m))?;
    let after = content.get(word.len()..).unwrap_or_default();
    let alone = after.is_empty() || after.starts_with([':', '.', '*', '_', ']', ')']) || after.starts_with(" -");
    alone.then(|| content.trim_end_matches(['*', '_', ']', ')']).trim_end().to_owned())
}
