//! The `seams` capability for Rust (see ../seams.rs): a trait and its `impl`s.
use tree_sitter::Node;

use crate::lang::seams::{Implements, Seams, implements, parent_is};
use crate::lang::text_of;

pub(in crate::lang) static CAP: Option<&Seams> =
    Some(&Seams { abstraction, implements: implemented, callee, plain, import, members: None });

fn abstraction<'t>(node: Node<'t>, _: &str) -> Option<Node<'t>> {
    (node.kind() == "trait_item").then(|| node.child_by_field_name("name")).flatten()
}

fn implemented(node: Node, text: &str) -> Vec<Implements> {
    let (Some(seam), Some(by)) = (node.child_by_field_name("trait"), node.child_by_field_name("type")) else {
        return Vec::new();
    };
    if node.kind() != "impl_item" {
        return Vec::new();
    }
    let mut out = implements(text_of(&seam, text), text_of(&by, text));
    // `impl<T: Display> Tr for T` implements it for every such type.
    out.open = node.child_by_field_name("type_parameters").is_some_and(|params| {
        let mut cursor = params.walk();
        let named = params.named_children(&mut cursor).filter_map(|p| p.child_by_field_name("name"));
        named.map(|n| text_of(&n, text)).any(|n| n == out.by)
    });
    vec![out]
}

fn callee<'t>(node: Node<'t>, _: &str) -> Option<Node<'t>> {
    let function = (node.kind() == "call_expression").then(|| node.child_by_field_name("function")).flatten()?;
    match function.kind() {
        "identifier" => Some(function),
        "scoped_identifier" => function.child_by_field_name("name"),
        "field_expression" => function.child_by_field_name("field"),
        _ => None,
    }
}

/// An attribute (`#[inline]`, `#[cfg(test)]`) changes how a function is built.
fn plain<'t>(node: Node<'t>, _: &str) -> Option<Node<'t>> {
    let attributed = node.prev_named_sibling().is_some_and(|s| s.kind() == "attribute_item");
    (node.kind() == "function_item" && parent_is(&node, &["source_file"]) && !attributed).then_some(node)
}

fn import(node: Node) -> bool {
    node.kind() == "use_declaration"
}
