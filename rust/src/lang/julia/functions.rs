//! The `functions` capability for Julia (see ../functions.rs): `function f(…)
//! … end`, `macro m(…) … end`, the short form `f(x) = …`, and `x -> …`.
use tree_sitter::Node;

use crate::lang::functions::{ANONYMOUS, Function, Functions, count_named, last_named, rest_of};
use crate::lang::{Span, text_of};

pub(in crate::lang) static CAP: Option<&Functions> = Some(&Functions { describe });

fn describe(node: Node, text: &str) -> Option<Function> {
    match node.kind() {
        "function_definition" | "macro_definition" => {
            let signature = node.named_child(0).filter(|s| s.kind() == "signature")?;
            let call = call_of(signature.named_child(0)?)?;
            Some(function(&node, rest_of(&node, &signature), call, text))
        }
        // `f(x) = x + 1`, `f(x::T) where T = …`: an assignment to a call.
        "assignment" => {
            let call = call_of(node.named_child(0)?)?;
            let body = last_named(&node)?;
            Some(function(&node, Span::of(&body), call, text))
        }
        "arrow_function_expression" => {
            let body = last_named(&node)?;
            let params = node.named_child(0).filter(|p| p.kind() == "argument_list");
            let params = params.map_or(1, |p| count_named(Some(p)));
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

/// The call a signature is, through `where` clauses and a return type.
fn call_of(node: Node) -> Option<Node> {
    match node.kind() {
        "call_expression" => Some(node),
        "where_expression" | "typed_expression" => call_of(node.named_child(0)?),
        _ => None,
    }
}

fn function(node: &Node, body: Span, call: Node, text: &str) -> Function {
    // `f`, `Base.show`; a functor `(s::S)(x)` has no name of its own.
    let callee = call.named_child(0).filter(|c| matches!(c.kind(), "identifier" | "field_expression" | "operator"));
    let name = callee.map_or(ANONYMOUS, |c| text_of(&c, text)).to_owned();
    let params = count_named(call.named_child(1).filter(|a| a.kind() == "argument_list"));
    // A method in Julia belongs to its generic function, not to a type.
    Function { name, owner: None, span: Span::of(node), body, params }
}
