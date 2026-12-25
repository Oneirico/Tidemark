//! A Python test that asserts only when something is raised (#223, see
//! ../../testing.rs, `Hollow`): in an `except`. Nothing raised, nothing
//! asserted.
use std::collections::HashSet;

use tree_sitter::Node;

use super::caught::{gives_an_answer, throws};
use crate::lang::text_of;

/// Whether every assertion (`sites`) is in a handler, and nothing else in
/// `body` fails the test when that does not run.
pub(super) fn on_error(body: Node, sites: &[Node], text: &str) -> bool {
    let written = text.get(body.byte_range()).unwrap_or_default();
    if sites.is_empty() || !written.contains("except") {
        return false;
    }
    if sites.iter().any(|s| in_a_loop(*s, body)) {
        return false;
    }
    let sites: HashSet<usize> = sites.iter().map(Node::id).collect();
    let mut todo = vec![(body, false, false)];
    while let Some((at, handling, aside)) = todo.pop() {
        let site = sites.contains(&at.id());
        let passes = if handling {
            site && denies(at, text)
        } else {
            site || !aside && (throws(at, text).is_some() || skips(at, text))
        };
        if passes {
            return false;
        }
        // What a function defined here raises is for its caller to catch.
        let aside = aside || matches!(at.kind(), "function_definition" | "lambda");
        let mut cursor = at.walk();
        for child in at.named_children(&mut cursor) {
            todo.push((child, handling || child.kind() == "except_clause", aside));
        }
    }
    !gives_an_answer(body, text)
}

/// Whether `node` is in a loop of the test's own. Over many inputs, "whatever
/// is raised is one of ours" is a fair thing to say, and that some raise
/// nothing is no fault.
fn in_a_loop(node: Node, body: Node) -> bool {
    let mut at = node;
    while at.id() != body.id() {
        if matches!(at.kind(), "for_statement" | "while_statement") {
            return true;
        }
        let Some(parent) = at.parent() else { return false };
        at = parent;
    }
    false
}

/// `pytest.skip(…)`, `self.skipTest(…)`: that nothing was raised is seen, and said.
fn skips(node: Node, text: &str) -> bool {
    node.kind() == "call"
        && node
            .child_by_field_name("function")
            .is_some_and(|f| matches!(text_of(&f, text), "pytest.skip" | "skip" | "self.skipTest"))
}

/// Whether the assertion `site`, in a handler, says that it must not run, or
/// what the error must not be: `assert False`, `assert "x" not in str(e)`.
fn denies(site: Node, text: &str) -> bool {
    if site.kind() == "assert_statement" {
        return site.named_child(0).is_none_or(|condition| negative(condition, text));
    }
    let callee = site.child_by_field_name("function").map_or("", |f| text_of(&f, text));
    let name = callee.rsplit('.').next().unwrap_or(callee);
    matches!(name, "fail" | "assertFalse" | "assertIsNone")
        || name.starts_with("assertNot")
        || name.starts_with("assertIsNot")
}

/// Whether a part of `condition` is a denial. One in an `or` or an `and` is
/// enough: what the whole means cannot be told.
fn negative(condition: Node, text: &str) -> bool {
    match condition.kind() {
        "false" | "none" | "integer" | "string" | "not_operator" => true,
        "comparison_operator" => {
            let mut cursor = condition.walk();
            let denies = condition
                .children_by_field_name("operators", &mut cursor)
                .any(|o| matches!(text_of(&o, text), "!=" | "not in" | "is not"));
            denies || condition.named_child(1).is_some_and(|right| right.kind() == "none")
        }
        "boolean_operator" | "parenthesized_expression" => {
            let mut cursor = condition.walk();
            condition.named_children(&mut cursor).any(|c| negative(c, text))
        }
        _ => false,
    }
}
