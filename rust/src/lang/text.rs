//! The `text` capability (see caps.rs): what a language writes that the
//! hygiene checks read — escape hatches (`escape-hatches`), environment reads
//! (`env`, `config-in-code`), string literals, literal assignments and
//! comparisons (`config-in-code`, `hidden-unicode`), and error handlers
//! (`error-handling`). Queries where one compiles on every grammar of the pack;
//! a predicate on a node where the grammars of one pack disagree on a kind.
use tree_sitter::{Node, Tree};

pub(in crate::lang) mod directive;

/// How much a finding weighs, before the check's own adjustments. Here rather
/// than the checks' `Severity`, because this layer imports nothing of theirs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    High,
    Medium,
    Low,
}

/// Where a hatch is written.
pub enum Site {
    /// A directive in a comment: a regular expression over a comment's text,
    /// so a string that merely mentions the directive is not one.
    Comment(&'static str),
    /// A directive a pattern cannot tell from its nearest prose, or whose reach
    /// depends on where the comment stands: a predicate on a comment's node.
    Directive(fn(&Node, &str) -> bool),
    /// Code: a query, one hatch per match, reported at its `@hatch` node.
    Query(&'static str),
    /// Code whose node kind exists in only some of the pack's grammars (TypeScript's
    /// `any`): a predicate on any node, since such a query would not compile on all.
    Node(fn(&Node, &str) -> bool),
}

/// A way to make a gate pass without satisfying it.
pub struct Hatch {
    pub kind: &'static str,
    pub level: Level,
    /// The finding's message: what the hatch does.
    pub what: &'static str,
    pub site: Site,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// The handler does nothing with the error.
    Swallowed,
    /// The handler catches every exception.
    Broad,
    /// The handler answers the failure with a literal or a default, so the
    /// caller cannot tell it from a real answer.
    Masked,
    /// The handler's only statements are a log line and a rethrow: the error
    /// goes on as it came, and is logged again at every layer it passes.
    LogRethrow,
}

/// An error handler worth a finding.
pub struct Handler {
    pub fault: Fault,
    pub level: Level,
    pub message: String,
    /// What it is, never where: the handler as written, whitespace collapsed.
    pub key: String,
    /// 0-based row it is reported at.
    pub row: usize,
    /// The bytes in which a comment documents the handler (a reason given on
    /// the handler or in its first statement), lowering it one step.
    pub why: (usize, usize),
}

/// A pair of nodes: an assignment's target and value, or a comparison's sides.
pub type Pair<'t> = (Node<'t>, Node<'t>);

/// The two sides of a `binary_expression` whose operator is one of `ops`:
/// the shape an equality test has in the grammars that name the node so.
pub(in crate::lang) fn binary_sides<'t>(node: &Node<'t>, ops: &[&str]) -> Option<Pair<'t>> {
    if node.kind() != "binary_expression" {
        return None;
    }
    let op = node.child_by_field_name("operator")?;
    if !ops.contains(&op.kind()) {
        return None;
    }
    Some((node.child_by_field_name("left")?, node.child_by_field_name("right")?))
}

pub struct Text {
    /// Comments only, as `@comment` (a Python docstring is prose, not a directive).
    pub comments: &'static str,
    pub hatches: &'static [Hatch],
    /// Reads of an environment variable: its name as `@name`. Where every
    /// variable reads alike (shell), also `@bare`, `@local` and `@sources`:
    /// see `checks/env.rs`, `reads`.
    pub env_reads: Option<&'static str>,
    /// Reads with a literal fallback: `@name`, and the fallback as `@value`.
    pub env_defaults: Option<&'static str>,
    /// The byte range of a string literal's contents, between its delimiters,
    /// when `node` is one.
    pub literal: fn(&Node, &str) -> Option<(usize, usize)>,
    /// A target given a value: `token = "…"`, `{ token: "…" }`, `f(token="…")`.
    pub assignment: for<'t> fn(&Node<'t>, &str) -> Option<Pair<'t>>,
    /// An equality comparison's two sides.
    pub comparison: for<'t> fn(&Node<'t>, &str) -> Option<Pair<'t>>,
    /// The handler `node` is, when it deserves a finding.
    pub handler: Option<fn(&Node, &str) -> Option<Handler>>,
    /// The handlers of a whole file that no node alone tells: one written as a
    /// call is a handler only if its name is bound to the library's (Python's
    /// `contextlib.suppress`). None where the language writes none.
    pub handler_calls: Option<fn(&Tree, &str) -> Vec<Handler>>,
    /// Inside test code written in a production file (Rust's `#[cfg(test)]`):
    /// a fixture there configures nothing. `None`: the pack's tests live in
    /// files of their own, which the checks already tell apart.
    pub in_test: Option<fn(&Node, &str) -> bool>,
}

/// Every node of `tree`, in pre-order.
pub fn each_node<'t>(tree: &'t Tree, mut visit: impl FnMut(Node<'t>)) {
    let mut cursor = tree.walk();
    loop {
        visit(cursor.node());
        if cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return;
            }
        }
    }
}

/// The contents of every string literal in `tree`, as byte ranges, in order.
pub fn literals(cap: &Text, tree: &Tree, text: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    each_node(tree, |n| out.extend((cap.literal)(&n, text)));
    out
}

/// `node`'s contents with `open` bytes and `close` bytes of delimiters removed.
pub fn inside(node: &Node, open: usize, close: usize) -> Option<(usize, usize)> {
    let from = node.start_byte().checked_add(open)?;
    let to = node.end_byte().checked_sub(close)?;
    (from <= to).then_some((from, to))
}

/// A handler's key: its source with whitespace collapsed, at most 80 characters.
pub fn key_of(source: &str) -> String {
    source.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(80).collect()
}

/// The last segment of a call that only reports, after a logger receiver
/// (`logger.warning`, `console.error`, `log::debug!`).
pub const LOG_LEVELS: &[&str] =
    &["log", "trace", "debug", "info", "notice", "warn", "warning", "error", "exception", "critical", "fatal"];

/// The strings between quotes in `text`, single or double, in order.
pub fn quoted(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find(['"', '\'']) {
        let quote = rest.get(start..=start).unwrap_or("\"");
        let after = rest.get(start + 1..).unwrap_or_default();
        let Some(end) = after.find(quote) else { break };
        out.push(after.get(..end).unwrap_or_default().to_owned());
        rest = after.get(end + 1..).unwrap_or_default();
    }
    out
}

/// Whether `callee`, as written, is a call that only reports: a level on a
/// logger (`logger.error`, `self._log.info`, `console.warn`, `log::error`), or
/// `log`, `print` and their kin alone. A bare `error` is not one: Julia's
/// `error(…)` throws.
pub fn is_log(callee: &str) -> bool {
    let parts: Vec<&str> = callee.split(['.', ':']).filter(|p| !p.is_empty()).collect();
    let Some((last, receiver)) = parts.split_last() else { return false };
    let last = last.to_ascii_lowercase();
    if receiver.is_empty() {
        return matches!(last.as_str(), "log" | "print" | "println" | "eprint" | "eprintln" | "printf");
    }
    let logger = receiver.iter().any(|p| {
        let p = p.trim_matches('_').to_ascii_lowercase();
        matches!(p.as_str(), "log" | "logger" | "logging" | "console" | "tracing") || p.ends_with("logger")
    });
    logger && LOG_LEVELS.contains(&last.as_str())
}

/// The named children of `node` that are not comments.
pub fn statements<'t>(node: &Node<'t>) -> Vec<Node<'t>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor).filter(|c| !c.kind().contains("comment")).collect()
}

#[cfg(test)]
mod tests;
