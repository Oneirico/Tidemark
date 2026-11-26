//! The `functions` capability for Python (see ../functions.rs). A `def`, not a
//! `lambda`: a lambda is one expression, and is read inside its function.
use tree_sitter::Node;

use crate::lang::functions::{ANONYMOUS, Function, Functions, count_named};
use crate::lang::{Span, text_of};

pub(in crate::lang) static CAP: Option<&Functions> = Some(&Functions { describe });

fn describe(node: Node, text: &str) -> Option<Function> {
    if node.kind() != "function_definition" {
        return None;
    }
    let body = node.child_by_field_name("body")?;
    let name = node.child_by_field_name("name").map_or(ANONYMOUS, |n| text_of(&n, text)).to_owned();
    let params = count_named(node.child_by_field_name("parameters"));
    Some(Function { name, span: Span::of(&node), body: Span::of(&body), params })
}
