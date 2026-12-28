//! Tests switched off, apart from tests that some runs skip (#232).
//!
//! `it.skip("title", …)` defines a test that never runs. Playwright's
//! `test.skip(condition, "why")` skips it where the condition holds, as a
//! `pytest.skip()` under an `if` does (#117): that is no hatch, and
//! `dark-tests` reads the ones no CI turns on.
use tree_sitter::Node;

use crate::lang::modules::inside;

const CONDITIONS: &[&str] =
    &["if_statement", "ternary_expression", "binary_expression", "catch_clause", "switch_case", "switch_default"];

/// The `it.skip` of a call that switches a test off on every run.
pub(super) fn is_skip(node: &Node, text: &str) -> bool {
    let Some(call) = node.parent().filter(|_| node.kind() == "member_expression") else { return false };
    let callee = call.kind() == "call_expression" && call.child_by_field_name("function") == Some(*node);
    let part = |field: &str| node.child_by_field_name(field).and_then(|n| text.get(n.byte_range()));
    let skips = matches!(part("object"), Some("it" | "test" | "describe")) && part("property") == Some("skip");
    if !callee || !skips {
        return false;
    }
    let Some(list) = call.child_by_field_name("arguments") else { return false };
    let mut cursor = list.walk();
    let mut given = list.named_children(&mut cursor).filter(|n| n.kind() != "comment");
    let (first, second) = (given.next().map(|n| n.kind()), given.next().map(|n| n.kind()));
    let defines = second.is_some_and(is_function) || given.any(|n| is_function(n.kind()));
    match first {
        // `test.skip()` and `test.skip(true, "why")` say nothing of when.
        None | Some("true") => defines || !inside(node, CONDITIONS),
        Some("string" | "template_string") => true,
        // A test without a title; before a reason it is the condition, as a callback.
        Some(kind) if is_function(kind) => second.is_none(),
        // `it.skip(TITLE, body)` reads as `test.skip(OFF, WHY)` does: counted.
        Some(kind) => defines || (is_name(kind) && second.is_some_and(is_name)),
    }
}

fn is_function(kind: &str) -> bool {
    matches!(kind, "arrow_function" | "function_expression")
}

fn is_name(kind: &str) -> bool {
    matches!(kind, "identifier" | "member_expression")
}
