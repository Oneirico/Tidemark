//! Where TypeScript's compiler refuses a new tag that has no branch (#142),
//! read from the source alone:
//!
//! - a `switch`, or an `if … else if` ladder, whose last branch takes the
//!   subject as `never`: `const rest: never = x`, `x satisfies never`,
//!   `assertNever(x)`;
//! - a `switch` with no `default` that ends a function whose written return
//!   type has no `undefined`: a tag without a case leaves the end reachable
//!   (TS2366, under `strict`);
//! - a table typed `Record<Kind, …>`, by annotation or `satisfies`: a missing
//!   key is an error. `Record<string, …>`, a `Partial` and an `as` promise
//!   nothing, and a union written out in place is a list of its own, which
//!   stays short when the vocabulary grows.
//!
//! A list declared once (`as const`, a union) is none of these: it closes the
//! vocabulary, and says nothing of the places that branch on it. What a name
//! stands for is not read: an alias of `string`, or one hiding an
//! `undefined`, is taken at its word.
use tree_sitter::Node;

use crate::lang::text_of;

/// `node` is a tag a subject is compared with, or a table.
pub(super) fn exhaustive(node: Node, text: &str) -> bool {
    if node.kind() == "object" {
        return typed_table(node, text);
    }
    let Some(parent) = node.parent() else { return false };
    if parent.kind() == "switch_case" {
        return parent.parent().and_then(|body| body.parent()).is_some_and(|s| switch(s, text));
    }
    ladder(parent, text)
}

fn children<'t>(node: Node<'t>) -> Vec<Node<'t>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor).filter(|c| c.kind() != "comment").collect()
}

fn switch(node: Node, text: &str) -> bool {
    let Some(body) = node.child_by_field_name("body") else { return false };
    match children(body).into_iter().find(|c| c.kind() == "switch_default") {
        Some(default) => takes_never(default, text),
        None => ends_a_typed_function(node, text),
    }
}

/// Whether `switch` is the last statement of a function that must return.
fn ends_a_typed_function(switch: Node, text: &str) -> bool {
    let Some(block) = switch.parent().filter(|b| b.kind() == "statement_block") else { return false };
    if children(block).last().map(|n| n.id()) != Some(switch.id()) {
        return false;
    }
    let Some(function) = block.parent() else { return false };
    let plain = matches!(
        function.kind(),
        "function_declaration" | "function_expression" | "arrow_function" | "method_definition"
    );
    let Some(returns) = function.child_by_field_name("return_type").filter(|_| plain) else { return false };
    let words = text_of(&returns, text).split(|c: char| !c.is_ascii_alphanumeric() && c != '_');
    !words.into_iter().any(|w| matches!(w, "undefined" | "void" | "any" | "unknown"))
}

/// Whether the `if` ladder whose condition holds `at` ends in a `never`.
fn ladder(mut at: Node, text: &str) -> bool {
    while matches!(at.kind(), "binary_expression" | "parenthesized_expression") {
        let Some(parent) = at.parent() else { return false };
        // A comparison inside a branch's body is no test of the ladder's.
        if parent.kind() == "if_statement" {
            return parent.child_by_field_name("condition").is_some_and(|c| c.id() == at.id())
                && last_else(parent, text);
        }
        at = parent;
    }
    false
}

fn last_else(mut ladder: Node, text: &str) -> bool {
    loop {
        let Some(branch) = ladder.child_by_field_name("alternative").and_then(|e| children(e).first().copied()) else {
            return false;
        };
        if branch.kind() != "if_statement" {
            return takes_never(branch, text);
        }
        ladder = branch;
    }
}

/// Whether `node` holds a value the compiler must find to be `never`.
fn takes_never(node: Node, text: &str) -> bool {
    // `x as never` tells the compiler, and asks it nothing.
    if node.kind() == "as_expression" {
        return false;
    }
    let is_never = |n: Node| text_of(&n, text).trim_start_matches(':').trim() == "never";
    let here = match node.kind() {
        "variable_declarator" => {
            node.child_by_field_name("value").is_some_and(|v| v.kind() != "as_expression")
                && node.child_by_field_name("type").is_some_and(is_never)
        }
        "satisfies_expression" => {
            let parts = children(node);
            parts.first().is_some_and(|v| v.kind() != "as_expression") && parts.last().copied().is_some_and(is_never)
        }
        // The two names the idiom goes by; its parameter is typed elsewhere.
        "call_expression" => {
            node.child_by_field_name("function")
                .is_some_and(|f| matches!(text_of(&f, text), "assertNever" | "assertUnreachable"))
                && node
                    .child_by_field_name("arguments")
                    .and_then(|a| children(a).first().copied())
                    .is_some_and(|a| a.kind() != "as_expression")
        }
        _ => false,
    };
    // A nested switch or ladder answers for its own subject, not this one.
    here || children(node)
        .into_iter()
        .filter(|c| !matches!(c.kind(), "switch_statement" | "if_statement"))
        .any(|c| takes_never(c, text))
}

/// `const LABEL: Record<Kind, string> = {…}`, or `{…} satisfies Record<…>`.
fn typed_table(table: Node, text: &str) -> bool {
    let mut value = table;
    while let Some(parent) = value.parent() {
        match parent.kind() {
            "parenthesized_expression" => value = parent,
            // `as const` keeps the type; any other `as` is a promise unchecked.
            "as_expression" if text_of(&parent, text).trim_end().ends_with("as const") => value = parent,
            "satisfies_expression" => return children(parent).last().is_some_and(|t| record_of_names(*t, text)),
            "variable_declarator" => {
                let annotation = parent.child_by_field_name("type").and_then(|t| children(t).first().copied());
                return annotation.is_some_and(|t| record_of_names(t, text));
            }
            _ => return false,
        }
    }
    false
}

/// `Record<K, …>`, `Readonly` or not, whose keys grow when a named type does.
fn record_of_names(node: Node, text: &str) -> bool {
    if node.kind() != "generic_type" {
        return false;
    }
    let name = node.child_by_field_name("name").map_or("", |n| text_of(&n, text));
    let Some(first) = node.child_by_field_name("type_arguments").and_then(|a| children(a).first().copied()) else {
        return false;
    };
    match name {
        "Readonly" => record_of_names(first, text),
        "Record" => {
            let mut members = Vec::new();
            union_members(first, &mut members);
            let named = |n: &Node| {
                matches!(n.kind(), "type_identifier" | "nested_type_identifier" | "lookup_type" | "generic_type")
                    && text_of(n, text) != "PropertyKey"
            };
            // One `string` in a union makes the whole of it `string`.
            members.iter().any(named) && members.iter().all(|m| named(m) || m.kind() == "literal_type")
        }
        _ => false,
    }
}

fn union_members<'t>(node: Node<'t>, out: &mut Vec<Node<'t>>) {
    if matches!(node.kind(), "union_type" | "parenthesized_type") {
        children(node).into_iter().for_each(|c| union_members(c, out));
    } else {
        out.push(node);
    }
}
