//! The `seams` capability for Julia (see ../seams.rs): an abstract type and
//! the types declared `<:` it.
use tree_sitter::Node;

use crate::lang::seams::{Implements, Seams, implements, parent_is};
use crate::lang::text_of;

pub(in crate::lang) static CAP: Option<&Seams> =
    Some(&Seams { abstraction, implements: implemented, callee, plain, import, members: None });

/// `Name`, `Name{T}` or `Name <: Super` in a type head: the name, and the supertype.
pub(super) fn head<'t>(node: &Node<'t>, text: &str) -> Option<(Node<'t>, Option<Node<'t>>)> {
    let head = node.named_child(0).filter(|h| h.kind() == "type_head")?.named_child(0)?;
    let name = |n: Node<'t>| if n.kind() == "parametrized_type_expression" { n.named_child(0) } else { Some(n) };
    if head.kind() == "binary_expression" {
        let op = head.child_by_field_name("operator").or_else(|| head.named_child(1));
        if op.is_some_and(|o| text_of(&o, text) == "<:") {
            return Some((name(head.named_child(0)?)?, head.named_child(2)));
        }
    }
    Some((name(head)?, None))
}

fn abstraction<'t>(node: Node<'t>, text: &str) -> Option<Node<'t>> {
    (node.kind() == "abstract_definition").then(|| head(&node, text).map(|(name, _)| name)).flatten()
}

fn implemented(node: Node, text: &str) -> Vec<Implements> {
    if !matches!(node.kind(), "abstract_definition" | "struct_definition") {
        return Vec::new();
    }
    let Some((name, Some(sup))) = head(&node, text) else { return Vec::new() };
    vec![implements(text_of(&sup, text), text_of(&name, text))]
}

fn callee<'t>(node: Node<'t>, _: &str) -> Option<Node<'t>> {
    let function = (node.kind() == "call_expression").then(|| node.named_child(0)).flatten()?;
    match function.kind() {
        "identifier" => Some(function),
        "field_expression" => function.named_child(1),
        _ => None,
    }
}

fn plain<'t>(node: Node<'t>, _: &str) -> Option<Node<'t>> {
    let function = node.kind() == "function_definition"
        || (node.kind() == "assignment" && node.named_child(0).is_some_and(|c| c.kind() == "call_expression"));
    (function && parent_is(&node, &["source_file", "module_definition"])).then_some(node)
}

fn import(node: Node) -> bool {
    matches!(node.kind(), "import_statement" | "using_statement")
}
