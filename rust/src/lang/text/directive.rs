//! Reading a suppression directive out of a comment (#166), for the tools whose
//! directive a pattern alone cannot tell from prose, or whose reach depends on
//! where the comment stands. What each one accepts is its tool's own grammar.
use tree_sitter::Node;

use crate::lang::text_of;

/// One comment in the text of a comment. A line may hold several, each with a
/// marker of its own: `# noqa: S602  # nosec B602`.
pub struct Part<'t> {
    /// What follows the marker, trimmed.
    pub text: &'t str,
    /// Whether the comment starts with it. A later one may be quoted by prose
    /// (`# add # nosec to silence it`), so it has to be the directive alone.
    pub first: bool,
}

/// The parts of a comment: `marker` starts each, and `/*` may start the first.
/// One inside backticks is quoted, not written: `` silence it with `# nosec` ``.
pub fn parts<'t>(node: &Node, text: &'t str, marker: &str) -> Vec<Part<'t>> {
    let body = text_of(node, text);
    let body = body.strip_prefix("/*").map_or(body, |b| b.strip_suffix("*/").unwrap_or(b));
    let body = body.strip_prefix(marker).unwrap_or(body);
    let mut quoted = false;
    let mut out = Vec::new();
    for (i, part) in body.split(marker).enumerate() {
        if !quoted {
            out.push(Part { text: part.trim(), first: i == 0 });
        }
        quoted ^= part.matches('`').count() % 2 == 1;
    }
    out
}

/// Whether nothing but indentation is before the comment on its line.
pub fn own_line(node: &Node, text: &str) -> bool {
    let before = text.get(..node.start_byte()).unwrap_or_default();
    before.rsplit('\n').next().unwrap_or_default().trim().is_empty()
}

/// Whether a bare directive's `rest` is no prose going on: nothing, a reason
/// set off by punctuation, or a rule's id (`B602`, `assert_used`).
pub fn alone(rest: &str) -> bool {
    let id = rest.split([',', ' ', '\t']).next().unwrap_or_default();
    !rest.starts_with(|c: char| c.is_alphabetic() || matches!(c, '`' | '\'' | '"'))
        || (id.contains(|c: char| c.is_ascii_digit() || c == '_') && !id.contains(['`', '\'', '"']))
}

/// `rest` when `text` starts with the word `name`: `nosec`, not `nosecurity`.
pub fn after_word<'t>(text: &'t str, name: &str) -> Option<&'t str> {
    let head = text.get(..name.len()).filter(|h| h.eq_ignore_ascii_case(name))?;
    let rest = text.get(head.len()..)?;
    (!rest.starts_with(|c: char| c.is_alphanumeric() || matches!(c, '_' | '-'))).then_some(rest)
}

/// Semgrep's `nosemgrep`, or its older `nosem`, bare or with rules (`nosemgrep:
/// a.b.c`), in any language's comment. Semgrep finds the word anywhere in a
/// line; here it starts a comment, or names a rule after another tool's
/// directive (`# noqa: S602 nosemgrep: a.b.c`): elsewhere it is prose.
pub fn is_nosemgrep(node: &Node, text: &str, marker: &str) -> bool {
    parts(node, text, marker).iter().any(|p| {
        if let Some(rest) = semgrep_word(p.text) {
            return p.first || rules(rest) || alone(rest.trim_start());
        }
        p.text.split_whitespace().zip(p.text.split_whitespace().skip(1)).any(|(word, id)| {
            matches!(word.to_ascii_lowercase().as_str(), "nosemgrep:" | "nosem:") && id.contains(['.', '-'])
        })
    })
}

fn semgrep_word(text: &str) -> Option<&str> {
    after_word(text, "nosemgrep").or_else(|| after_word(text, "nosem"))
}

fn rules(rest: &str) -> bool {
    rest.strip_prefix([':', '=']).is_some_and(|r| r.trim_start().starts_with(|c: char| c.is_alphanumeric()))
}
