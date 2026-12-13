//! The `functions` capability for Go (see ../functions.rs): functions and
//! methods with a body, a method named `Type.name` after its receiver so that
//! every type's `String` is not one name; function literals are anonymous.
use tree_sitter::Node;

use crate::lang::functions::{ANONYMOUS, Function, Functions};
use crate::lang::{Span, text_of};

pub(in crate::lang) static CAP: Option<&Functions> = Some(&Functions { describe });

fn describe(node: Node, text: &str) -> Option<Function> {
    let (name, owner) = match node.kind() {
        "function_declaration" => (text_of(&node.child_by_field_name("name")?, text).to_owned(), None),
        "method_declaration" => {
            let name = text_of(&node.child_by_field_name("name")?, text);
            let owner = receiver(node, text);
            let name = match &owner {
                Some(owner) => format!("{owner}.{name}"),
                None => name.to_owned(),
            };
            (name, owner)
        }
        // Even one assigned to a field: the literal is not the type's method.
        "func_literal" => (ANONYMOUS.to_owned(), None),
        _ => return None,
    };
    // A declaration without a body is implemented elsewhere (assembly): not a function.
    let body = node.child_by_field_name("body")?;
    Some(Function { name, owner, span: Span::of(&node), body: Span::of(&body), params: params(node) })
}

/// What the caller passes: `a, b int` is two; an unnamed `int` is one. The
/// receiver is its own list, declared and not passed.
fn params(node: Node) -> usize {
    let Some(list) = node.child_by_field_name("parameters") else { return 0 };
    let mut cursor = list.walk();
    let declared: Vec<Node> =
        list.named_children(&mut cursor).filter(|p| p.kind().ends_with("parameter_declaration")).collect();
    declared
        .iter()
        .map(|p| {
            let mut cursor = p.walk();
            p.children_by_field_name("name", &mut cursor).count().max(1)
        })
        .sum()
}

/// The receiver's type without its pointer or type arguments:
/// `func (s *Store[K]) Get` is `Store`.
pub(super) fn receiver(node: Node, text: &str) -> Option<String> {
    let list = node.child_by_field_name("receiver")?;
    let mut cursor = list.walk();
    let declared = list.named_children(&mut cursor).find(|p| p.kind() == "parameter_declaration")?;
    let mut ty = declared.child_by_field_name("type")?;
    loop {
        ty = match ty.kind() {
            "pointer_type" | "parenthesized_type" => ty.named_child(0)?,
            "generic_type" => ty.child_by_field_name("type")?,
            _ => break,
        };
    }
    Some(text_of(&ty, text).to_owned())
}
