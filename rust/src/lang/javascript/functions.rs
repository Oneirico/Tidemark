//! The `functions` capability for JavaScript and TypeScript (see ../functions.rs).
use tree_sitter::Node;

use crate::lang::functions::{ANONYMOUS, Function, Functions, count_named};
use crate::lang::{Span, text_of};

pub(in crate::lang) static CAP: Option<&Functions> = Some(&Functions { describe });

pub(super) const KINDS: &[&str] = &[
    "function_declaration",
    "generator_function_declaration",
    "function_expression",
    "generator_function",
    "arrow_function",
    "method_definition",
];

fn describe(node: Node, text: &str) -> Option<Function> {
    if !KINDS.contains(&node.kind()) {
        return None;
    }
    // A signature or overload has no body: it declares, it does not run.
    let body = node.child_by_field_name("body")?;
    let params = match node.child_by_field_name("parameters") {
        Some(list) => count_named(Some(list)),
        None => usize::from(node.child_by_field_name("parameter").is_some()),
    };
    let name = node
        .child_by_field_name("name")
        .or_else(|| bound_to(node))
        .map_or_else(|| ANONYMOUS.to_owned(), |n| text_of(&n, text).to_owned());
    Some(Function { name, span: Span::of(&node), body: Span::of(&body), params })
}

/// The name a function expression is bound to: `const load = () => …`,
/// `{ load: function () {…} }`, `this.load = …`, a class field `load = () => …`.
fn bound_to(node: Node) -> Option<Node> {
    let parent = node.parent()?;
    let field = match parent.kind() {
        "variable_declarator" => "name",
        "pair" => "key",
        "assignment_expression" => "left",
        "public_field_definition" => "name",
        "field_definition" => "property",
        _ => return None,
    };
    parent.child_by_field_name(field).filter(|n| n.id() != node.id())
}
