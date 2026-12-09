//! A literal in one spelling, so two copies compare equal however each is
//! written: quotes, escaped quotes and runs of whitespace do not count, nor
//! does the order of an object's keys, nor Python's `True`/`None` against
//! JavaScript's `true`/`null`.
use crate::lang::literals::Value;

/// Past this many characters a key is shortened (see `key`).
const KEY_CHARS: usize = 72;
/// What a shortened key keeps of the literal.
const PREFIX_CHARS: usize = 56;
/// Past this many characters a message shows the literal shortened.
const SHOWN_CHARS: usize = 160;

pub struct Normal {
    /// A string's words, joined by one space; an object's `rendered` form.
    pub text: String,
    /// What the finding is keyed by.
    pub key: String,
    /// What the message quotes.
    pub shown: String,
    pub object: bool,
    /// A string's words, an object's entries.
    pub size: usize,
}

pub fn normalise(value: &Value) -> Normal {
    let rendered = render(value);
    let (text, object, size) = match value {
        // An object only of flags, numbers and measures is a call's options
        // (`{ recursive: true }`, a query's `select`) or a style, not a rule's payload.
        Value::Map(entries) if entries.iter().all(|(_, v)| setting(v)) => (rendered.clone(), true, 0),
        Value::Map(entries) => (rendered.clone(), true, entries.len()),
        Value::Text(s) => {
            let plain = unescape(s);
            let w = words(&plain);
            // `"4px 8px"`, `"0 0 auto"`: a style's measures, which `style-literals`
            // judges. A word is one with a letter or a digit: `"a || b"` is two.
            let size = if setting(value) { 0 } else { w.iter().filter(|w| spoken(w)).count() };
            (w.join(" "), false, size)
        }
        Value::Atom(_) | Value::List(_) => (rendered.clone(), false, 0),
    };
    let shown = if rendered.chars().count() > SHOWN_CHARS {
        format!("{}…", rendered.chars().take(SHOWN_CHARS).collect::<String>())
    } else {
        rendered.clone()
    };
    Normal { text, key: key(&rendered), shown, object, size }
}

/// A flag, a number, or a string only of measures.
fn setting(value: &Value) -> bool {
    match value {
        Value::Atom(_) => true,
        Value::Text(s) => words(s).iter().all(|w| measure(w)),
        Value::List(_) | Value::Map(_) => false,
    }
}

/// A colour (`#fff`), or a number with or without its unit (`12px`, `-1.5rem`, `50%`), or `auto`.
fn measure(word: &str) -> bool {
    let digits = word.strip_prefix('-').unwrap_or(word);
    let colour = word.strip_prefix('#').is_some_and(|h| !h.is_empty() && h.chars().all(|c| c.is_ascii_hexdigit()));
    colour || word == "auto" || digits.starts_with(|c: char| c.is_ascii_digit() || c == '.')
}

fn spoken(word: &str) -> bool {
    word.chars().any(char::is_alphanumeric)
}

pub fn words(s: &str) -> Vec<&str> {
    s.split_whitespace().collect()
}

/// `\"` and `\'` are the quote they escape: `'it\'s'` is `"it's"`.
fn unescape(s: &str) -> String {
    s.replace("\\\"", "\"").replace("\\'", "'").replace("\\`", "`")
}

fn render(value: &Value) -> String {
    match value {
        Value::Text(s) => format!("\"{}\"", words(&unescape(s)).join(" ").replace('"', "\\\"")),
        Value::Atom(a) => match a.as_str() {
            "True" => "true".to_owned(),
            "False" => "false".to_owned(),
            "None" | "undefined" => "null".to_owned(),
            _ => a.clone(),
        },
        Value::List(items) => format!("[{}]", items.iter().map(render).collect::<Vec<_>>().join(", ")),
        Value::Map(entries) => {
            let mut pairs: Vec<String> =
                entries.iter().map(|(k, v)| format!("\"{}\": {}", unescape(k), render(v))).collect();
            pairs.sort();
            format!("{{{}}}", pairs.join(", "))
        }
    }
}

/// The literal as rendered, or, past `KEY_CHARS`, its opening and a hash of
/// the whole. A key is what a baseline lists and a reviewer reads, so it
/// stays short and says what the literal is; the hash is over every
/// character, so two long literals that open alike are still two keys. It
/// is 64 bits of FNV-1a: stable across builds and platforms (std's hasher
/// promises neither), and two literals sharing a 56-character opening would
/// have to be among some four billion such for a collision to be likely.
fn key(rendered: &str) -> String {
    if rendered.chars().count() <= KEY_CHARS {
        return rendered.to_owned();
    }
    let prefix: String = rendered.chars().take(PREFIX_CHARS).collect();
    format!("{prefix}… #{:016x}", fnv1a(rendered))
}

fn fnv1a(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}
