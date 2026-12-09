//! A name's stem, for `spelling`: what two spellings of one name share. It
//! is kept conservative, because a stem that is too eager joins two names
//! that mean different things, and every such join is a false finding:
//!
//! - the name is split into words at `_` and at case changes (`HTTPServer` →
//!   `http`, `server`), and lowercased;
//! - a list's trailing word that says it is a list of field names (`ARGS`,
//!   `FIELDS`, `KEYS`, `NAMES`, …) goes: `INJECTED_ARGS` names what is
//!   injected;
//! - each word loses a plural `s` (not `ss`), then one of `ion`, `ed` or
//!   `ing` when enough is left to be a word: `Injected`, `Injection` and
//!   `_INJECTED` all stem to `inject`.
//!
//! Nothing else is dropped: `UserModel` and `UserSchema` stay apart (an
//! ORM model and its wire schema are two roles by design), and so do
//! `Config` and `Configuration`.

/// Words that say a constant lists field names, not values.
const LIST_WORDS: [&str; 11] =
    ["args", "arguments", "attrs", "attributes", "columns", "fields", "headers", "keys", "names", "params", "props"];

/// Whether a constant's name says it lists field names (`INJECTED_ARGS`,
/// `KEYS`). Most lists of strings are a vocabulary (`STATUSES`, `TIERS`): two
/// lists of one vocabulary are no data shape, and a vocabulary's values are
/// no type's fields.
pub(super) fn lists_fields(name: &str) -> bool {
    words(name).last().is_some_and(|w| LIST_WORDS.contains(&w.as_str()))
}

pub(super) fn stem(name: &str, list: bool) -> String {
    let mut words = words(name);
    if list && words.len() > 1 && words.last().is_some_and(|w| LIST_WORDS.contains(&w.as_str())) {
        words.pop();
    }
    words.iter().map(|w| word(w)).collect::<Vec<_>>().join("_")
}

/// Lowercase words, split at `_`, digits kept with their word.
fn words(name: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let chars: Vec<char> = name.chars().collect();
    let mut current = String::new();
    for (i, &c) in chars.iter().enumerate() {
        if c == '_' || !c.is_alphanumeric() {
            out.extend((!current.is_empty()).then(|| std::mem::take(&mut current)));
            continue;
        }
        let prev = i.checked_sub(1).and_then(|p| chars.get(p)).copied();
        let next = chars.get(i.saturating_add(1)).copied();
        // `aB` starts a word, and so does `B` in `ABc` (`HTTPServer`).
        let acronym_ends = |p: char| p.is_uppercase() && next.is_some_and(char::is_lowercase);
        let boundary =
            c.is_uppercase() && prev.is_some_and(|p| p.is_lowercase() || p.is_ascii_digit() || acronym_ends(p));
        if boundary && !current.is_empty() {
            out.push(std::mem::take(&mut current));
        }
        current.extend(c.to_lowercase());
    }
    out.extend((!current.is_empty()).then_some(current));
    out
}

/// One word's stem: a plural `s`, then one of `ion`, `ed`, `ing`, each only
/// when at least four letters are left.
fn word(w: &str) -> String {
    let w = w.strip_suffix('s').filter(|r| r.len() >= 4 && !r.ends_with('s')).unwrap_or(w);
    for suffix in ["ion", "ed", "ing"] {
        if let Some(rest) = w.strip_suffix(suffix).filter(|r| r.len() >= 4) {
            return rest.to_owned();
        }
    }
    w.to_owned()
}
