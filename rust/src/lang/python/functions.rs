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
    // `*` and `/` mark where keyword-only and positional-only parameters
    // begin; they are not parameters.
    let markers = |list: Node| {
        let mut cursor = list.walk();
        list.named_children(&mut cursor)
            .filter(|p| matches!(p.kind(), "keyword_separator" | "positional_separator"))
            .count()
    };
    let list = node.child_by_field_name("parameters");
    let params = count_named(list).saturating_sub(list.map_or(0, markers));
    let owner = owner(node, text);
    Some(Function { name, owner, span: Span::of(&node), body: Span::of(&body), params })
}

/// The class whose body defines `node`, through its decorators. A `def` nested
/// in a method is the method's, not the class's; a function defined elsewhere
/// and assigned to a class attribute is defined where it is written.
fn owner(node: Node, text: &str) -> Option<String> {
    let at = node.parent().filter(|p| p.kind() == "decorated_definition").unwrap_or(node);
    let class = at.parent().filter(|b| b.kind() == "block")?.parent().filter(|c| c.kind() == "class_definition")?;
    Some(text_of(&class.child_by_field_name("name")?, text).to_owned())
}
