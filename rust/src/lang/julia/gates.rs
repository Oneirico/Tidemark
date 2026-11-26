//! The `gates` capability for Julia (see ../gates.rs). A Julia test file has
//! no imports of its own to follow: `using` brings in packages, not values.
use tree_sitter::Node;

use crate::lang::functions::last_named;
use crate::lang::gates::{Callee, Gates, Reads, Skips, Value, descendants, first_named};
use crate::lang::text_of;

pub(in crate::lang) static CAP: Option<&Gates> = Some(&Gates {
    value,
    string,
    callee,
    assignments: "(assignment . (identifier) @name (operator) (_) @value .)",
    top: &["assignment", "const_statement"],
    // Julia runs the block when the variable IS set: `if haskey(ENV, "X")`.
    skips: Some(&Skips {
        sites: "(if_statement condition: (_) @cond) (elseif_clause condition: (_) @cond)",
        runs_when_set: true,
        held,
    }),
    reads: Some(&Reads { read, assertion, negated, loops: "(for_binding . (identifier) @name (_) @over .)" }),
    imports: None,
});

fn value<'t, 's>(node: Node<'t>, text: &'s str) -> Value<'t, 's> {
    let named = |i: u32| node.named_child(i);
    match node.kind() {
        "identifier" if text_of(&node, text) == "nothing" => Value::Falsy,
        "identifier" if !is_member(&node) => Value::Name(text_of(&node, text)),
        "boolean_literal" if text_of(&node, text) == "false" => Value::Falsy,
        "string_literal" if string(node, text).is_some_and(|s| s.is_empty()) => Value::Falsy,
        "parenthesized_expression" => first_named(&node).map_or(Value::Other, Value::Same),
        "unary_expression" => match (named(0).map(|o| text_of(&o, text)), last_named(&node)) {
            (Some("!"), Some(arg)) => Value::Not(arg),
            _ => Value::Other,
        },
        "binary_expression" => binary(node, text),
        "call_expression" => call(node, text),
        "index_expression" => match (named(0), named(1).and_then(|i| env_name(&i, text))) {
            (Some(object), Some(name)) if text_of(&object, text) == "ENV" => Value::Env(name),
            (Some(object), _) => Value::Derived(object),
            _ => Value::Other,
        },
        "ternary_expression" => match (named(0), named(1), named(2)) {
            (Some(cond), Some(then), Some(otherwise)) => Value::Choose { cond, then, otherwise },
            _ => Value::Other,
        },
        _ => Value::Other,
    }
}

/// `b` in `a.b`: a field, not a reference to a name.
fn is_member(node: &Node) -> bool {
    node.parent()
        .is_some_and(|p| p.kind() == "field_expression" && p.named_child(0).is_some_and(|o| o.id() != node.id()))
}

fn binary<'t, 's>(node: Node<'t>, text: &'s str) -> Value<'t, 's> {
    let (Some(left), Some(op), Some(right)) = (node.named_child(0), node.named_child(1), node.named_child(2)) else {
        return Value::Other;
    };
    let falsy = |n: Node| matches!(value(n, text), Value::Falsy);
    let other = if falsy(right) { Some(left) } else { falsy(left).then_some(right) };
    match text_of(&op, text) {
        "&&" => Value::And(left, right),
        "||" => Value::Or(left, right),
        "*" => Value::Join(left, right),
        "===" | "==" => other.map_or(Value::Other, Value::Missing),
        "!==" | "!=" => other.map_or(Value::Other, Value::Same),
        _ => Value::Other,
    }
}

/// `haskey(ENV, "X")`, `get(ENV, "X", …)` read X; `isnothing(x)` holds when x is absent.
fn call<'t, 's>(node: Node<'t>, text: &'s str) -> Value<'t, 's> {
    let Some(name) = callee(node, text).filter(|c| !c.qualified).map(|c| c.name) else { return Value::Other };
    let mut cursor = node.walk();
    let args: Vec<Node> = node
        .named_children(&mut cursor)
        .find(|c| c.kind() == "argument_list")
        .map(|a| {
            let mut inner = a.walk();
            a.named_children(&mut inner).collect()
        })
        .unwrap_or_default();
    match (name, args.first(), args.get(1)) {
        ("haskey" | "get", Some(env), Some(key)) if text_of(env, text) == "ENV" => {
            content(key, text).map_or(Value::Other, Value::Env)
        }
        ("isnothing" | "isempty", Some(arg), None) => Value::Missing(*arg),
        _ => Value::Other,
    }
}

/// `["X"]` in `ENV["X"]`.
fn env_name<'s>(node: &Node, text: &'s str) -> Option<&'s str> {
    let only = (node.kind() == "vector_expression" && node.named_child_count() == 1).then(|| node.named_child(0))??;
    content(&only, text)
}

fn content<'s>(node: &Node, text: &'s str) -> Option<&'s str> {
    let only = (node.kind() == "string_literal" && node.named_child_count() == 1).then(|| node.named_child(0))??;
    (only.kind() == "content").then(|| text_of(&only, text))
}

fn string(node: Node, text: &str) -> Option<String> {
    if node.kind() != "string_literal" {
        return None;
    }
    let mut cursor = node.walk();
    let parts: Vec<Node> = node.named_children(&mut cursor).collect();
    if parts.iter().any(|p| p.kind() == "string_interpolation") {
        return None;
    }
    Some(parts.iter().filter(|p| p.kind() == "content").map(|p| text_of(p, text)).collect())
}

fn callee<'s>(node: Node, text: &'s str) -> Option<Callee<'s>> {
    if node.kind() != "call_expression" {
        return None;
    }
    let function = node.named_child(0)?;
    match function.kind() {
        "identifier" => Some(Callee { name: text_of(&function, text), qualified: false }),
        "field_expression" => Some(Callee { name: text_of(&last_named(&function)?, text), qualified: true }),
        _ => None,
    }
}

fn read(callee: &Callee) -> bool {
    matches!(callee.name, "read" | "readlines")
}

/// The macro a macro call names: `test` for `@test …`.
fn macro_name<'s>(node: &Node, text: &'s str) -> Option<&'s str> {
    let id = (node.kind() == "macrocall_expression").then(|| node.named_child(0))??;
    (id.kind() == "macro_identifier").then(|| last_named(&id).map(|n| text_of(&n, text)))?
}

fn assertion(node: Node, text: &str) -> bool {
    macro_name(&node, text) == Some("test")
}

fn negated(node: Node, text: &str) -> bool {
    descendants(node).into_iter().any(|n| match n.kind() {
        "unary_expression" => n.named_child(0).is_some_and(|o| text_of(&o, text) == "!"),
        "call_expression" => callee(n, text).is_some_and(|c| c.name == "isnothing"),
        "binary_expression" => matches!(value(n, text), Value::Missing(_)),
        _ => false,
    })
}

/// A test is an assertion macro; `@testset` only groups them.
fn is_test(node: &Node, text: &str) -> bool {
    matches!(
        macro_name(node, text),
        Some("test" | "test_throws" | "test_logs" | "test_warn" | "test_nowarn" | "test_broken" | "test_skip")
    )
}

/// The tests in the branch the condition guards, not in the branches after it.
fn held(cond: Node, text: &str) -> usize {
    let Some(branch) = cond.parent() else { return 0 };
    let mut cursor = branch.walk();
    let body: Vec<Node> = branch
        .named_children(&mut cursor)
        .filter(|c| c.id() != cond.id() && !matches!(c.kind(), "elseif_clause" | "else_clause"))
        .collect();
    body.into_iter().flat_map(descendants).filter(|n| is_test(n, text)).count()
}
