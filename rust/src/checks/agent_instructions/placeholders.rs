//! A template's placeholder left in: what a generator wrote for a person to
//! replace, still there.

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
        out.extend(bracketed(&prose).into_iter().map(|text| Placeholder { text, line }));
        out.extend(marker(&prose).map(|text| Placeholder { text, line }));
    }
    out
}

/// `<project name>`: prose between angle brackets. Not an HTML tag (`<br>`,
/// `<a href="x">`), an autolink (`<https://x>`) or a type (`Vec<T>`): those
/// have no space between words, or have `=`, `:`, `/` or quotes.
fn bracketed(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = line;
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
            out.push(format!("<{inner}>"));
        }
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
