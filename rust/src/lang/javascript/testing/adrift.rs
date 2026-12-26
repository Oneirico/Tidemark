//! Calls of the file's own async functions that nothing waits for (#225, see
//! ../../testing.rs, `Hollow`). What such a function throws is a rejection,
//! so a helper that asserts cannot fail the test that does not wait for it.
use std::collections::{HashMap, HashSet};

use tree_sitter::{Node, Tree};

use super::caught::SIGNALS;
use crate::lang::text::each_node;
use crate::lang::text_of;

/// Every call that is a statement of its own, of a name the file gives to
/// async functions only, by node id.
pub(super) fn adrift(tree: &Tree, text: &str) -> HashSet<usize> {
    let mut calls = Vec::new();
    // By name: whether everything the file calls so is an async function.
    let mut names: HashMap<&str, bool> = HashMap::new();
    each_node(tree, |node| match node.kind() {
        "expression_statement" => calls.extend(node.named_child(0).and_then(|said| called(said, text))),
        "function_declaration" | "generator_function_declaration" | "variable_declarator" => {
            let value = node.child_by_field_name("value").unwrap_or(node);
            let function = matches!(value.kind(), "function_declaration" | "arrow_function" | "function_expression");
            let mut cursor = value.walk();
            let is_async = function && value.children(&mut cursor).any(|c| c.kind() == "async");
            if let Some(name) = node.child_by_field_name("name") {
                *names.entry(text_of(&name, text)).or_insert(true) &= is_async;
            }
        }
        // A parameter or a destructured name of the same spelling is another thing.
        "identifier" | "shorthand_property_identifier_pattern" if is_bound(node) => {
            names.insert(text_of(&node, text), false);
        }
        _ => {}
    });
    calls.into_iter().filter(|(name, _)| names.get(name) == Some(&true)).map(|(_, id)| id).collect()
}

/// The name `said` calls and its id, unless it is given what tells the runner
/// that the test is over (`check(done)`).
fn called<'s>(said: Node, text: &'s str) -> Option<(&'s str, usize)> {
    if said.kind() != "call_expression" {
        return None;
    }
    let name = said.child_by_field_name("function").filter(|f| f.kind() == "identifier")?;
    let arguments = said.child_by_field_name("arguments")?;
    let mut cursor = arguments.walk();
    let told = arguments
        .named_children(&mut cursor)
        .any(|a| a.kind() == "identifier" && (text_of(&a, text) == "reject" || SIGNALS.contains(&text_of(&a, text))));
    (!told).then(|| (text_of(&name, text), said.id()))
}

/// Whether `node` is a name a pattern or a list of parameters binds.
fn is_bound(node: Node) -> bool {
    node.kind() != "identifier"
        || node.parent().is_some_and(|p| match p.kind() {
            "formal_parameters" | "array_pattern" | "rest_pattern" => true,
            "required_parameter" | "optional_parameter" => {
                p.child_by_field_name("pattern").is_some_and(|n| n.id() == node.id())
            }
            "arrow_function" => p.child_by_field_name("parameter").is_some_and(|n| n.id() == node.id()),
            _ => false,
        })
}
