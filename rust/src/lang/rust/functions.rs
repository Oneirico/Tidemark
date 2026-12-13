//! The `functions` capability for Rust (see ../functions.rs): `fn` items with
//! a body, named `Type::name` inside an `impl` or a `trait` so that every
//! check's `fn run` is not one name; closures are anonymous.
use tree_sitter::Node;

use crate::lang::functions::{ANONYMOUS, Function, Functions, count_named};
use crate::lang::{Span, text_of};

pub(in crate::lang) static CAP: Option<&Functions> = Some(&Functions { describe });

fn describe(node: Node, text: &str) -> Option<Function> {
    match node.kind() {
        "function_item" => {
            let body = node.child_by_field_name("body")?;
            let name = node.child_by_field_name("name").map_or(ANONYMOUS, |n| text_of(&n, text));
            let owner = owner(node, text);
            let name = match &owner {
                Some(owner) => format!("{owner}::{name}"),
                None => name.to_owned(),
            };
            Some(Function { name, owner, span: Span::of(&node), body: Span::of(&body), params: params(node) })
        }
        "closure_expression" => {
            let body = node.child_by_field_name("body")?;
            let params = count_named(node.child_by_field_name("parameters"));
            Some(Function {
                name: ANONYMOUS.to_owned(),
                owner: None,
                span: Span::of(&node),
                body: Span::of(&body),
                params,
            })
        }
        _ => None,
    }
}

/// Parameters other than the receiver: `self` is declared, not passed.
fn params(node: Node) -> usize {
    let Some(list) = node.child_by_field_name("parameters") else { return 0 };
    let mut cursor = list.walk();
    list.named_children(&mut cursor).filter(|p| p.kind() == "parameter").count()
}

/// The type an `impl` is for, or the trait a default method belongs to,
/// without generic arguments: `impl<T> Check for Size<T>` is `Size`. A `fn`
/// nested in a method's body is in a block, not an `impl`: it has none.
pub(super) fn owner(node: Node, text: &str) -> Option<String> {
    let holder = node.parent().filter(|p| p.kind() == "declaration_list")?.parent()?;
    let named = match holder.kind() {
        "impl_item" => holder.child_by_field_name("type")?,
        "trait_item" => holder.child_by_field_name("name")?,
        _ => return None,
    };
    let base = if named.kind() == "generic_type" { named.child_by_field_name("type")? } else { named };
    Some(text_of(&base, text).to_owned())
}
