//! The `text` capability for this pack (see ../text.rs).
use tree_sitter::Node;

use crate::lang::text::{Fault, Handler, Hatch, Level, Pair, Site, Text, inside, key_of, statements};

pub(in crate::lang) static CAP: Option<&Text> = Some(&Text {
    comments: "[(line_comment) (block_comment)] @comment",
    hatches: HATCHES,
    env_reads: Some(ENV_READS),
    env_defaults: Some(ENV_DEFAULTS),
    literal,
    assignment,
    comparison,
    handler: Some(handler),
});

static HATCHES: &[Hatch] = &[
    Hatch {
        kind: "test-skip",
        level: Level::Low,
        what: "a test is skipped",
        site: Site::Query(r#"((macro_identifier) @hatch (#eq? @hatch "@test_skip"))"#),
    },
    Hatch {
        kind: "test-broken",
        level: Level::Low,
        what: "a test is marked broken",
        site: Site::Query(r#"((macro_identifier) @hatch (#eq? @hatch "@test_broken"))"#),
    },
];

const ENV_READS: &str = r#"
(index_expression
  (identifier) @_e
  (vector_expression . (string_literal (content) @name) .)
  (#eq? @_e "ENV"))
(call_expression
  (identifier) @_f
  (argument_list . (identifier) @_e . (string_literal (content) @name))
  (#match? @_f "^(get|haskey)$") (#eq? @_e "ENV"))
"#;

const ENV_DEFAULTS: &str = r#"
(call_expression
  (identifier) @_f
  (argument_list . (identifier) @_e . (string_literal (content) @name) . (string_literal) @value .)
  (#eq? @_f "get") (#eq? @_e "ENV"))
"#;

fn literal(node: &Node, text: &str) -> Option<(usize, usize)> {
    if node.kind() != "string_literal" {
        return None;
    }
    let quotes = if text.get(node.byte_range()).is_some_and(|s| s.starts_with("\"\"\"")) { 3 } else { 1 };
    inside(node, quotes, quotes)
}

/// `token = "…"`, a keyword argument `f(; token = "…")`, a pair `"token" => "…"`.
fn assignment<'t>(node: &Node<'t>, text: &str) -> Option<Pair<'t>> {
    let parts = statements(node);
    let [target, op, value] = parts.as_slice() else { return None };
    let op = text.get(op.byte_range()).unwrap_or_default();
    let assigns = matches!(node.kind(), "assignment" | "named_argument") && op == "=";
    let pairs = node.kind() == "binary_expression" && op == "=>" && target.kind() == "string_literal";
    (assigns || pairs).then_some((*target, *value))
}

fn comparison<'t>(node: &Node<'t>, text: &str) -> Option<Pair<'t>> {
    let parts = statements(node);
    match (node.kind(), parts.as_slice()) {
        ("binary_expression", [left, op, right])
            if matches!(text.get(op.byte_range()), Some("==" | "!=" | "===" | "!==")) =>
        {
            Some((*left, *right))
        }
        _ => None,
    }
}

/// An empty `catch`, or one holding only `nothing`. A name on the `catch` line
/// with no `;` before it is the exception's variable, not the body.
fn handler(node: &Node, text: &str) -> Option<Handler> {
    if node.kind() != "catch_clause" {
        return None;
    }
    let row = node.start_position().row;
    let body = statements(node);
    let bound = body.first().is_some_and(|first| {
        let between = text.get(node.start_byte()..first.start_byte()).unwrap_or_default();
        first.kind() == "identifier" && first.start_position().row == row && !between.contains(';')
    });
    let empty = body.iter().skip(usize::from(bound)).all(|s| text.get(s.byte_range()) == Some("nothing"));
    empty.then(|| Handler {
        fault: Fault::Swallowed,
        level: Level::Medium,
        message: "an empty catch: the error is discarded without a trace".to_owned(),
        key: key_of(text.get(node.byte_range()).unwrap_or_default()),
        row,
        why: (node.start_byte(), node.end_byte()),
    })
}
