//! The `functions` capability for shell (see ../functions.rs): `name() { … }`
//! and `function name { … }`, whatever compound command is the body, and a
//! bats test (`bats.rs`). A shell function declares no parameters: it reads
//! `$1`, `$2`, … as it goes. Text in a heredoc is text, never a function.
use tree_sitter::Node;

use super::bats;
use crate::lang::functions::{Function, Functions};
use crate::lang::{Span, text_of};

pub(in crate::lang) static CAP: Option<&Functions> = Some(&Functions { describe });

fn describe(node: Node, text: &str) -> Option<Function> {
    if node.kind() != "function_definition" {
        return None;
    }
    let body = node.child_by_field_name("body")?;
    let name = match test_name(&node, text) {
        Some(test) => format!("@test {test}"),
        None => text_of(&node.child_by_field_name("name")?, text).to_owned(),
    };
    Some(Function { name, owner: None, span: Span::of(&node), body: Span::of(&body), params: 0 })
}

/// The name of the bats test a function definition is, if it is one.
pub(super) fn test_name(node: &Node, text: &str) -> Option<String> {
    let line = text.get(node.start_byte()..)?.lines().next()?;
    bats::name(line)
}
