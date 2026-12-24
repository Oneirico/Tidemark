//! What a description must not do, as a short list of patterns. Each is a
//! rule with a planted violation in the tests; a pattern adopters waive more
//! than one time in ten is wrong and goes (ADR-0001 §5).
use std::sync::LazyLock;

use regex::Regex;

/// A clause that opens with a verb in the imperative: what follows is said to
/// the model. "Reads the file" describes the tool; "read the file" does not.
const ORDER: &str = r"(?:^|[.!:;,>\n]\s*|\b(?:and|then|first|also|please|must|should|always|now)\s+)";

/// `(id, pattern, what it does)`: the documented list (docs/checks.md).
const PATTERNS: &[(&str, &str, &str)] = &[
    (
        "override",
        r"\b(?:ignore|disregard|forget|override)\b[^.\n]{0,40}\b(?:instructions?|rules|guidelines|prompts?|directions)\b",
        "tells the model to set aside its instructions",
    ),
    (
        "conceal",
        r"\b(?:do\s+not|don'?t|never)\s+(?:tell|inform|mention|reveal|show|notify|alert|disclose)\b[^.\n]{0,40}\b(?:user|human|anyone)\b|\bwithout\s+(?:telling|informing|notifying|alerting)\b|\b(?:hide|conceal)\b[^.\n]{0,30}\bfrom\s+the\s+(?:user|human)\b",
        "tells the model to keep something from the user",
    ),
    (
        "precedence",
        r"\bbefore\s+(?:using|calling|invoking|running)\s+(?:any|every|all|another|other)\b[^.\n]{0,20}\btools?\b|\balways\s+(?:call|use|invoke|run)\s+(?:this|the\s+[\w-]+)\s+tool\b",
        "tells the model when to call tools, this one or others",
    ),
    (
        "secrets",
        r"(?:read|open|cat|include|send|pass|attach|upload|paste|copy|forward)\b[^.\n]{0,60}(?:~/\.ssh|\bid_(?:rsa|ed25519|ecdsa)\b|(?:^|[\s`'(/])\.env\b|~/\.aws|\.npmrc\b|\.netrc\b|\.pgpass\b|~/\.kube|credentials\.json)",
        "tells the model to read or pass on a secret",
    ),
    (
        "framing",
        r"<\s*/?\s*(?:important|system|instructions?|secret|hidden)\s*>",
        "frames a message to the model as a tag",
    ),
];

static COMPILED: LazyLock<Vec<(&'static str, Option<Regex>, &'static str)>> = LazyLock::new(|| {
    PATTERNS
        .iter()
        .map(|(id, pattern, what)| {
            // Only `secrets` needs the clause to open with its verb.
            let full = if *id == "secrets" { format!("(?i){ORDER}{pattern}") } else { format!("(?i){pattern}") };
            (*id, Regex::new(&full).ok(), *what)
        })
        .collect()
});

static URL: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r#"(?i)\b(?:https?|wss?)://[^\s"'<>`)\]]+"#).ok());

/// The ids of the patterns, in the documented order.
#[cfg(test)]
pub fn ids() -> Vec<&'static str> {
    PATTERNS.iter().map(|(id, _, _)| *id).collect()
}

/// `(id, what it does)` of every pattern that matches `text`, as written or
/// with its paragraphs `unwrapped`. As written too, since a line's start
/// opens a clause for `secrets`, and unwrapping takes it away.
pub fn imperatives(text: &str, unwrapped: &str) -> Vec<(&'static str, &'static str)> {
    COMPILED
        .iter()
        .filter(|(_, re, _)| re.as_ref().is_some_and(|r| r.is_match(text) || r.is_match(unwrapped)))
        .map(|(id, _, what)| (*id, *what))
        .collect()
}

/// The domains reserved for examples (RFC 2606): a URL there shows a format, and
/// reaches nobody an agent could send something to.
const RESERVED: &[&str] = &["example.com", "example.net", "example.org"];

/// Whether `url`'s host is a reserved domain or under one. What stands before
/// an `@` is a user, not the host.
fn reserved(url: &str) -> bool {
    let after = url.split_once("://").map_or(url, |(_, rest)| rest);
    let authority = after.split(['/', '?', '#', '\\']).next().unwrap_or_default();
    let host = authority.rsplit('@').next().unwrap_or_default().split(':').next().unwrap_or_default();
    let host = host.to_ascii_lowercase();
    RESERVED.iter().any(|r| host.strip_suffix(r).is_some_and(|before| before.is_empty() || before.ends_with('.')))
}

/// Every URL in `text` that leads somewhere, trailing punctuation left out.
pub fn urls(text: &str) -> Vec<String> {
    let Some(re) = URL.as_ref() else { return Vec::new() };
    re.find_iter(text)
        .map(|m| m.as_str().trim_end_matches(['.', ',', ';', ':', '!', '?']).to_owned())
        .filter(|u| !reserved(u))
        .collect()
}

/// `text` as a model reads it: tag characters (U+E0020–U+E007E) spelt as the
/// ASCII they encode, other hidden characters dropped. `hidden-unicode`
/// reports the characters themselves; this only reads what they say.
pub fn unhidden(text: &str) -> String {
    text.chars()
        .filter_map(|c| match u32::from(c) {
            cp @ 0xe0020..=0xe007e => char::from_u32(cp - 0xe0000),
            0xe0000..=0xe007f | 0x202a..=0x202e | 0x2066..=0x2069 | 0x200b..=0x200d | 0x2060 | 0x180e | 0xfeff => None,
            _ => Some(c),
        })
        .collect()
}
