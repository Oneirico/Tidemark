//! Which bidirectional controls of a right-to-left text only place its words
//! (#154). A control reorders what it spans, to its closer or the end of the
//! line. Trojan Source needs no override for that: an isolate around the end
//! of a comment shows the code after it as part of the comment. So what a
//! span holds is asked, not only what the file is written in.
use std::collections::BTreeSet;
use std::sync::LazyLock;

use regex::Regex;

use super::writing::is_right_to_left;

static ESCAPE: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"\\.").ok());

/// `<b>`, `</a>`, `<a href="%{path}">`; not `<a" + x + ">`.
static TAG: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r#"</?[A-Za-z][\w:-]*(?:\s+[\w:-]+\s*=\s*(?:"[^"]*"|'[^']*'|[^\s"'<>;]+))*\s*/?>"#).ok()
});

/// What ends or begins a comment, a statement or a command: a span that holds
/// one may show code as text.
static BOUNDARY: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\*/|/\*|-->|<!--|\*\)|\(\*|-\}|\{-|\?>|<\?|;|&&|\|\||\$\(|(?:^|\s)#\s").ok());

/// The end of the string a span is in, then no more than closes its line.
static CLOSED: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r#"^([^"']*)["'][\s,]*$"#).ok());

/// `{name}`, `%{name}`, `${name}`, `%(name)s`, `%1$s`, `$1`.
static PLACEHOLDER: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"[%$]?\{[\w.:-]*\}|%\(\w+\)[a-z]|%(?:\d+\$)?[a-z]|\$\w+").ok());

/// Spans open at once in a line that places words: catalogues nest two. Each
/// is read to its end, so a line of nothing but openers must not be.
const DEPTH: usize = 8;

struct Open {
    at: usize,
    isolate: bool,
}

/// The byte in `line` of each control that only places text: one that opens a
/// span which `holds_text`, and its closer. A closer with nothing to close
/// does nothing. An override turns letters round, whatever it holds.
pub fn placing(line: &str) -> BTreeSet<usize> {
    let mut open: Vec<Open> = Vec::new();
    let mut out = BTreeSet::new();
    for (at, c) in line.char_indices() {
        if open.len() > DEPTH {
            return BTreeSet::new();
        }
        match c {
            '\u{202a}' | '\u{202b}' | '\u{202d}' | '\u{202e}' => open.push(Open { at, isolate: false }),
            '\u{2066}'..='\u{2068}' => open.push(Open { at, isolate: true }),
            '\u{202c}' | '\u{2069}' => {
                let isolate = c == '\u{2069}';
                // An isolate's closer closes the embeddings in it; an
                // embedding's reaches past no isolate.
                let to = match isolate {
                    true => open.iter().rposition(|o| o.isolate),
                    false => open.len().checked_sub(1).filter(|i| open.get(*i).is_some_and(|o| !o.isolate)),
                };
                let Some(to) = to else {
                    out.insert(at);
                    continue;
                };
                for (i, span) in open.split_off(to).iter().enumerate() {
                    if holds_text(line, span.at, at) {
                        out.insert(span.at);
                        out.extend((i == 0).then_some(at));
                    }
                }
            }
            _ => {}
        }
    }
    out.extend(open.iter().filter(|o| holds_text(line, o.at, line.len())).map(|o| o.at));
    out
}

/// Whether the span opened at `from` is text from right to left, or nothing
/// but placeholders, with no more of the line in it than its own string.
fn holds_text(line: &str, from: usize, to: usize) -> bool {
    let regexes = (ESCAPE.as_ref(), TAG.as_ref(), BOUNDARY.as_ref(), CLOSED.as_ref(), PLACEHOLDER.as_ref());
    let (Some(escape), Some(tag), Some(boundary), Some(closed), Some(placeholder)) = regexes else { return false };
    let mut chars = line.get(from..to).unwrap_or_default().chars();
    if matches!(chars.next(), None | Some('\u{202d}' | '\u{202e}')) {
        return false;
    }
    let held = escape.replace_all(chars.as_str(), " ");
    let held = tag.replace_all(&held, " ");
    if boundary.is_match(&held) {
        return false;
    }
    let text = match closed.captures(&held).and_then(|c| c.get(1)) {
        Some(text) => text.as_str(),
        None if held.contains(['"', '\'']) => return false,
        None => &held,
    };
    text.chars().any(is_right_to_left) || !placeholder.replace_all(text, "").contains(char::is_alphanumeric)
}
