//! Python's two wide-open doors (#13): `Any` in an annotation, and a
//! `__getattr__` that forwards to a wrapped object.
use tree_sitter::Node;

use crate::lang::modules::inside;
use crate::lang::text_of;

/// `Any`, `typing.Any` or `t.Any` under an annotation: a parameter's, a
/// return's, a variable's or field's, or a `type X = …` alias, nested in a
/// generic or not. Read from the tree, so `Any` as a value (`cast(Any, x)`,
/// `from typing import Any`, an old-style alias `Json = dict[str, Any]`) and
/// a string annotation are not counted: only an annotation turns the checker
/// off for the value it annotates.
pub(super) fn is_any(node: &Node, text: &str) -> bool {
    if node.kind() != "identifier" || text_of(node, text) != "Any" {
        return false;
    }
    // `typing.Any` is `Any` as the attribute; `Any.x` is something else.
    let qualified = node.parent().filter(|p| p.kind() == "attribute");
    let named = qualified.is_none_or(|a| a.child_by_field_name("attribute").is_some_and(|n| n.id() == node.id()));
    named && inside(node, &["type"])
}

/// A method `__getattr__(self, name)` that returns `getattr(self.<attr>,
/// name)` anywhere in its own body: its class's interface is whatever the
/// wrapped object's is. One that raises `AttributeError` or computes a value
/// answers for itself; a module's `__getattr__(name)` has no `self` to forward
/// from.
pub(super) fn is_getattr_forward(node: &Node, text: &str) -> bool {
    if node.kind() != "function_definition"
        || node.child_by_field_name("name").map(|n| text_of(&n, text)) != Some("__getattr__")
    {
        return false;
    }
    let Some(params) = node.child_by_field_name("parameters") else { return false };
    let mut cursor = params.walk();
    // `name: str` is named by its first child.
    let names: Vec<&str> = params
        .named_children(&mut cursor)
        .filter_map(|p| if p.kind() == "typed_parameter" { p.named_child(0) } else { Some(p) })
        .map(|p| text_of(&p, text))
        .collect();
    let [me, name] = names.as_slice() else { return false };
    let Some(body) = node.child_by_field_name("body") else { return false };
    returns_forward(&body, me, name, text)
}

/// A `return` in `node`'s statements, not in a nested function or class.
fn returns_forward(node: &Node, me: &str, name: &str, text: &str) -> bool {
    let mut cursor = node.walk();
    node.named_children(&mut cursor).any(|child| match child.kind() {
        "function_definition" | "class_definition" | "decorated_definition" | "lambda" => false,
        "return_statement" => child.named_child(0).is_some_and(|v| forwards(&v, me, name, text)),
        _ => returns_forward(&child, me, name, text),
    })
}

/// `getattr(self.<attr>, name)`, with or without a default.
fn forwards(value: &Node, me: &str, name: &str, text: &str) -> bool {
    let callee = value.child_by_field_name("function").map(|f| text_of(&f, text));
    let Some(args) = value.child_by_field_name("arguments").filter(|_| value.kind() == "call") else { return false };
    let mut cursor = args.walk();
    let args: Vec<Node> = args.named_children(&mut cursor).collect();
    let (Some(target), Some(asked)) = (args.first(), args.get(1)) else { return false };
    let wrapped = target.kind() == "attribute"
        && target.child_by_field_name("object").is_some_and(|o| o.kind() == "identifier" && text_of(&o, text) == me);
    callee == Some("getattr")
        && args.len() <= 3
        && wrapped
        && asked.kind() == "identifier"
        && text_of(asked, text) == name
}
