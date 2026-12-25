//! Ruff's own suppression comments (#182): `ignore`, `disable` … `enable` and
//! `file-ignore`, each with its rules in brackets. They do what `# noqa` does,
//! so they count as it does. One ruff refuses suppresses nothing and is not
//! counted: no rules, no `]`, another case, or in a place it does not read.
use tree_sitter::Node;

use crate::lang::text::directive::{alone, own_line, parts};

/// `ignore[…]`, or a `disable[…]` that ends: with its block, or its `enable[…]`.
pub(super) fn is_ignore(node: &Node, text: &str) -> bool {
    reaches_file(node, text) == Some(false)
}

/// `file-ignore[…]`, or a `disable[…]` that holds to the end of the file.
pub(super) fn is_ignore_file(node: &Node, text: &str) -> bool {
    reaches_file(node, text) == Some(true)
}

/// Whether the comment is one of ruff's, and if so for the whole file.
fn reaches_file(node: &Node, text: &str) -> Option<bool> {
    let found = parts(node, text, "#").into_iter().filter_map(|p| {
        let d = directive(p.text).filter(|d| p.first || alone(d.reason))?;
        reach(&d, node, text)
    });
    found.reduce(|a, b| a || b)
}

fn reach(d: &Directive, node: &Node, text: &str) -> Option<bool> {
    let module = node.start_position().column == 0;
    match d.action {
        "ignore" => Some(false),
        "disable" if own_line(node, text) => Some(module && !enabled(text.get(node.end_byte()..)?, d.list)),
        "file-ignore" if module => Some(true),
        _ => None,
    }
}

/// How many near misses to look at: past them the `disable` stays the file's.
const NEAR: usize = 64;

/// Whether a line of `after` at module level enables these rules again. Ruff
/// wants the same ones in the same order; another list ends nothing. Looked
/// for as written, not by reading each comment: a file may hold thousands.
fn enabled(after: &str, list: &str) -> bool {
    let end = format!("enable[{list}]");
    after.match_indices(&end).take(NEAR).any(|(at, _)| {
        let line = after.get(..at).and_then(|b| b.rsplit('\n').next()).unwrap_or_default();
        let comment = line.strip_prefix('#').and_then(|l| l.rsplit('#').next());
        let ruff = comment.and_then(|c| c.trim_start().strip_prefix("ruff"));
        ruff.is_some_and(|r| r.trim() == ":")
    })
}

struct Directive<'t> {
    action: &'t str,
    /// The rules, as written between the brackets.
    list: &'t str,
    /// What follows the `]`.
    reason: &'t str,
}

/// `ruff: <action>[<rule>, …]` at the start of a comment.
fn directive(comment: &str) -> Option<Directive<'_>> {
    let rest = comment.strip_prefix("ruff")?.trim_start().strip_prefix(':')?;
    let (action, rest) = rest.split_once('[')?;
    let (list, reason) = rest.split_once(']')?;
    // A comma may end the list; between two rules there is one.
    let mut rules = list.trim().strip_suffix(',').unwrap_or(list).split(',').map(str::trim);
    let named = rules.all(|r| !r.is_empty() && r.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'));
    named.then_some(Directive { action: action.trim(), list, reason: reason.trim_start() })
}
