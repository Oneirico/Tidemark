//! The `seams` capability for Python (see ../seams.rs). An abstraction is a
//! class built on `ABC` or `ABCMeta`; a `Protocol` is not one, since what
//! satisfies it never names it.
use tree_sitter::Node;

use crate::lang::seams::{Implements, Seams, bare, implements, parent_is};
use crate::lang::text_of;

pub(in crate::lang) static CAP: Option<&Seams> =
    Some(&Seams { abstraction, implements: implemented, callee, plain, import, members: None });

fn bases<'t>(node: &Node<'t>) -> Vec<Node<'t>> {
    let Some(list) = node.child_by_field_name("superclasses") else { return Vec::new() };
    let mut cursor = list.walk();
    list.named_children(&mut cursor).collect()
}

fn abstraction<'t>(node: Node<'t>, text: &str) -> Option<Node<'t>> {
    if node.kind() != "class_definition" {
        return None;
    }
    let abstract_base = |b: &Node| {
        let base = if b.kind() == "keyword_argument" { b.child_by_field_name("value") } else { Some(*b) };
        base.is_some_and(|b| matches!(bare(text_of(&b, text)).as_str(), "ABC" | "ABCMeta"))
    };
    bases(&node).iter().any(abstract_base).then(|| node.child_by_field_name("name")).flatten()
}

fn implemented(node: Node, text: &str) -> Vec<Implements> {
    if node.kind() != "class_definition" {
        return Vec::new();
    }
    let by = node.child_by_field_name("name").map_or("", |n| text_of(&n, text));
    bases(&node)
        .iter()
        .filter(|b| matches!(b.kind(), "identifier" | "attribute" | "subscript"))
        .map(|b| implements(text_of(b, text), by))
        .collect()
}

fn callee<'t>(node: Node<'t>, _: &str) -> Option<Node<'t>> {
    let function = (node.kind() == "call").then(|| node.child_by_field_name("function")).flatten()?;
    match function.kind() {
        "identifier" => Some(function),
        "attribute" => function.child_by_field_name("attribute"),
        _ => None,
    }
}

fn plain<'t>(node: Node<'t>, _: &str) -> Option<Node<'t>> {
    (node.kind() == "function_definition" && parent_is(&node, &["module"])).then_some(node)
}

fn import(node: Node) -> bool {
    matches!(node.kind(), "import_statement" | "import_from_statement" | "future_import_statement")
}
