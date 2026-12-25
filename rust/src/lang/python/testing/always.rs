//! Python's conditions that are always true (see ../../testing.rs, `Hollow`):
//! `x == 2 or True`, `len(x) >= 0`.
use tree_sitter::Node;

use crate::lang::text_of;

/// What an assertion asserts to be true, as written.
pub(super) const CONDITIONS: &str = r#"
(assert_statement . (_) @condition) @assert
(call
  function: (attribute
    object: (identifier) @_self (#eq? @_self "self")
    attribute: (identifier) @_true (#eq? @_true "assertTrue"))
  arguments: (argument_list . (_) @condition)) @assert
"#;

/// Where a file gives `len` a meaning of its own, in whatever scope: a
/// function, a parameter, an import or a variable of that name may answer
/// anything.
pub(super) const REBINDS: &str = r#"
([
  (function_definition name: (identifier) @name)
  (class_definition name: (identifier) @name)
  (parameters (identifier) @name)
  (lambda_parameters (identifier) @name)
  (typed_parameter (identifier) @name)
  (default_parameter name: (identifier) @name)
  (typed_default_parameter name: (identifier) @name)
  (assignment left: (identifier) @name)
  (named_expression name: (identifier) @name)
  (pattern_list (identifier) @name)
  (tuple_pattern (identifier) @name)
  (list_pattern (identifier) @name)
  (for_statement left: (identifier) @name)
  (for_in_clause left: (identifier) @name)
  (as_pattern_target (identifier) @name)
  (aliased_import alias: (identifier) @name)
  (import_from_statement name: (dotted_name (identifier) @name))
  (import_statement name: (dotted_name . (identifier) @name))
] (#eq? @name "len"))
"#;

/// `condition` without the parentheses around it and the comments they hold,
/// where it is always true (see `holds`).
pub(super) fn always<'t>(condition: Node<'t>, text: &str, builtin: bool) -> Option<Node<'t>> {
    let mut at = condition;
    while at.kind() == "parenthesized_expression" {
        at = inside(at)?;
    }
    holds(at, text, builtin).then_some(at)
}

/// What a pair of parentheses holds, past any comment.
fn inside(parentheses: Node) -> Option<Node> {
    let mut cursor = parentheses.walk();
    parentheses.named_children(&mut cursor).find(|c| c.kind() != "comment")
}

/// Whether `condition` holds whatever the code does. A constant alone
/// (`assert True`) is not one: that is an assertion of nothing, which
/// `Asserts::trivial` names. `builtin` says whether `len` is Python's own.
fn holds(condition: Node, text: &str, builtin: bool) -> bool {
    match condition.kind() {
        "parenthesized_expression" => inside(condition).is_some_and(|inner| holds(inner, text, builtin)),
        "boolean_operator" => {
            let side = |field| condition.child_by_field_name(field);
            let (Some(left), Some(right)) = (side("left"), side("right")) else { return false };
            let either = side("operator").is_some_and(|o| o.kind() == "or");
            let certain = |n| truthy(n, text) || holds(n, text, builtin);
            let (left, right) = (certain(left), certain(right));
            if either { left || right } else { left && right }
        }
        "comparison_operator" => builtin && no_length_is_negative(condition, text),
        _ => false,
    }
}

/// A constant that counts as true: `True`, `1`, `"a message"`.
fn truthy(node: Node, text: &str) -> bool {
    match node.kind() {
        "true" => true,
        "integer" => text_of(&node, text).bytes().any(|b| (b'1'..=b'9').contains(&b)),
        "string" => {
            let mut cursor = node.walk();
            node.named_children(&mut cursor).any(|c| c.kind() == "string_content" && !text_of(&c, text).is_empty())
        }
        "parenthesized_expression" => inside(node).is_some_and(|inner| truthy(inner, text)),
        _ => false,
    }
}

/// `len(x) >= 0` and `0 <= len(x)`; not `0 <= len(x) <= 5`, which has a bound.
fn no_length_is_negative(node: Node, text: &str) -> bool {
    let (Some(left), Some(right), 2) = (node.named_child(0), node.named_child(1), node.named_child_count()) else {
        return false;
    };
    let mut cursor = node.walk();
    let operator = node.children_by_field_name("operators", &mut cursor).next().map(|o| o.kind());
    let (length, zero) = match operator {
        Some(">=") => (left, right),
        Some("<=") => (right, left),
        _ => return false,
    };
    text_of(&zero, text) == "0" && is_len(length, text)
}

fn is_len(node: Node, text: &str) -> bool {
    node.kind() == "call"
        && node.child_by_field_name("function").is_some_and(|f| f.kind() == "identifier" && text_of(&f, text) == "len")
}
