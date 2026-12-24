//! The custom properties a text names, whatever language it is in: which it
//! reads (`var(--ink)`), and which it names in any other way — a declaration,
//! `setProperty("--ink", …)`, a style object's key, `@property`, a `style`
//! attribute. A scan of the text, so it holds for a language no pack reads
//! (`.scss`, a server's template); it says "named", not "defined".
use std::collections::BTreeSet;
use std::sync::LazyLock;

use regex::Regex;

/// A custom property's name, after what reads it, if anything does.
/// `getPropertyValue` reads one from code, as `var` does from a style.
static NAME: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r#"(?i)(\bvar\(\s*|getPropertyValue\(\s*["'`]\s*)?--([a-z_][\w-]*)?"#).ok());

/// What follows a name when the rest of it is worked out as the code runs:
/// `--bg-${name}`, `--bg-#{$name}`, `--bg-{{ name }}`, `"--bg-" + name`.
static BUILT: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r#"^(?:[$#@]?\{|\$\w|%[sd(]|<\?|["'`]\s*(?:\+|\.\s|~|%\s|<>))"#).ok());

/// That a text writes styles: what a command's own `--${flag}` is not beside.
static STYLES: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(?i)var\(\s*--|setProperty|:root|CSSProperties").ok());

/// A property and the token its value reads: `padding: "0 var(--gap)"`.
static USED: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r#"(?i)([\w-]+)["']?\s*:\s*["'`]?([^;:{}\n"'`]*\bvar\(\s*--[^;{}\n"'`]*)"#).ok());

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Names {
    pub read: BTreeSet<String>,
    pub named: BTreeSet<String>,
    /// The beginning of each name built as the code runs: `--bg-`, or `--`
    /// alone in a text that writes styles.
    pub built: BTreeSet<String>,
}

pub fn names(text: &str) -> Names {
    let mut out = Names::default();
    let (Some(name), Some(built)) = (NAME.as_ref(), BUILT.as_ref()) else { return out };
    if !text.contains("--") {
        return out;
    }
    let mut bare = false;
    for found in name.captures_iter(text) {
        let Some(whole) = found.get(0) else { continue };
        let reads = found.get(1).is_some();
        // `.card--wide` is a class, and `----` a rule in a comment.
        let before = text.get(..whole.start()).and_then(|t| t.chars().next_back());
        if !reads && before.is_some_and(|c| c.is_alphanumeric() || c == '-' || c == '_') {
            continue;
        }
        let rest = text.get(whole.end()..).unwrap_or_default();
        let grows = built.is_match(rest);
        match (found.get(2).map(|n| format!("--{}", n.as_str())), reads) {
            (Some(n), false) if grows => out.built.insert(n),
            (Some(n), false) => out.named.insert(n),
            (Some(n), true) if !grows => out.read.insert(n),
            (None, false) => {
                bare |= grows;
                false
            }
            _ => false,
        };
    }
    if bare && STYLES.as_ref().is_some_and(|s| s.is_match(text)) {
        out.built.insert("--".to_owned());
    }
    out
}

/// Each property a text gives a value that reads a token, with the value.
pub fn uses(text: &str) -> Vec<(&str, &str)> {
    let Some(used) = USED.as_ref() else { return Vec::new() };
    if !text.contains("var(") {
        return Vec::new();
    }
    used.captures_iter(text).filter_map(|c| Some((c.get(1)?.as_str(), c.get(2)?.as_str()))).collect()
}

/// The tokens `value` reads: `(name, whether it has a fallback, where the
/// text after it begins)`, in order, a fallback's own reads too.
fn reads(value: &str) -> impl Iterator<Item = (&str, bool, usize)> {
    let found = NAME.as_ref().map(|re| re.captures_iter(value));
    found.into_iter().flatten().filter_map(move |c| {
        c.get(1)?;
        let name = c.get(2)?;
        let rest = value.get(name.end()..)?.trim_start();
        let fallback = rest.starts_with(',');
        let name = value.get(name.start().checked_sub(2)?..name.end())?;
        (fallback || rest.starts_with(')')).then_some((name, fallback, c.get(0)?.end()))
    })
}

/// Every token `value` reads, in order.
pub fn tokens_read(value: &str) -> Vec<&str> {
    reads(value).map(|(name, _, _)| name).collect()
}

/// The tokens `value` cannot do without that are not `known`. One with a
/// fallback can be missing; the fallback then has to hold, and is only looked
/// at when the token it stands in for is not known either.
pub fn missing(value: &str, known: impl Fn(&str) -> bool) -> Vec<&str> {
    let mut out = Vec::new();
    let mut from = 0;
    for (name, fallback, end) in reads(value) {
        if end <= from {
            continue;
        }
        match (known(name), fallback) {
            (true, true) => from = end + closing(value.get(end..).unwrap_or_default()),
            (false, false) => out.push(name),
            _ => {}
        }
    }
    out
}

/// Up to the `)` that closes the call `rest` is inside.
fn closing(rest: &str) -> usize {
    let mut depth = 0usize;
    for (i, c) in rest.char_indices() {
        match c {
            '(' => depth += 1,
            ')' if depth == 0 => return i,
            ')' => depth -= 1,
            _ => {}
        }
    }
    rest.len()
}
