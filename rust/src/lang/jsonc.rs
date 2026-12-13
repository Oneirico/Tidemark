//! JSON with comments and trailing commas, as TypeScript reads its configs
//! (`tsconfig.json`, `jsconfig.json`). `serde_json` refuses both, so they
//! are taken out first. A config read, not a pack: nothing here knows a
//! language.
use serde_json::{Map, Value};

/// `text` as JSON, or None when it is not JSON even so.
pub fn value(text: &str) -> Option<Value> {
    serde_json::from_str(&strict(text.trim_start_matches('\u{feff}'))).ok()
}

/// `text` as a JSON object, or None when it is not one.
pub fn object(text: &str) -> Option<Map<String, Value>> {
    match value(text) {
        Some(Value::Object(o)) => Some(o),
        _ => None,
    }
}

/// `text` with every `//` and `/* */` comment outside a string removed, and
/// every comma that only a `}` or `]` follows. Line breaks are kept.
pub fn strict(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    // A comma, and the space after it, are written once the next token shows
    // it is not trailing.
    let mut held: Option<String> = None;
    while let Some(c) = chars.next() {
        let space = held.as_mut().unwrap_or(&mut out);
        match c {
            '/' if matches!(chars.peek(), Some('/' | '*')) => comment(&mut chars, space),
            c if c.is_whitespace() => space.push(c),
            c => {
                if let Some(space) = held.take() {
                    if c != '}' && c != ']' {
                        out.push(',');
                    }
                    out.push_str(&space);
                }
                if c == ',' {
                    held = Some(String::new());
                    continue;
                }
                out.push(c);
                if c == '"' {
                    string(&mut chars, &mut out);
                }
            }
        }
    }
    if let Some(space) = held {
        out.push(',');
        out.push_str(&space);
    }
    out
}

/// The rest of a comment after its `/`: a line comment's line break is kept.
fn comment(chars: &mut std::iter::Peekable<std::str::Chars>, space: &mut String) {
    match chars.next() {
        Some('/') => space.extend(chars.find(|c| *c == '\n')),
        _ => block(chars),
    }
}

/// Past a block comment's closing `*/`.
fn block(chars: &mut std::iter::Peekable<std::str::Chars>) {
    let mut star = false;
    for c in chars.by_ref() {
        if star && c == '/' {
            return;
        }
        star = c == '*';
    }
}

/// The rest of a string after its opening quote, escapes as written.
fn string(chars: &mut std::iter::Peekable<std::str::Chars>, out: &mut String) {
    while let Some(c) = chars.next() {
        out.push(c);
        match c {
            '\\' => out.extend(chars.next()),
            '"' => return,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests;
