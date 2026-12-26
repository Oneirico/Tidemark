//! Calls of the file's own `async def`s that nothing awaits (#225, see
//! ../../testing.rs, `Hollow`): such a call only makes a coroutine, and what
//! it would have asserted never runs.
use std::collections::{HashMap, HashSet};

use tree_sitter::{Node, Tree};

use crate::lang::text::each_node;
use crate::lang::text_of;

/// Every call that is a statement of its own, of a name the file gives to
/// `async def`s only, bare or on `self`, by node id.
pub(super) fn adrift(tree: &Tree, text: &str) -> HashSet<usize> {
    let mut calls = Vec::new();
    // By name: whether everything the file calls so is an `async def`.
    let mut names: HashMap<&str, bool> = HashMap::new();
    each_node(tree, |node| match node.kind() {
        "expression_statement" => calls.extend(node.named_child(0).and_then(|said| called(said, text))),
        "function_definition" => {
            // A decorator may make it an ordinary function (`@async_to_sync`).
            let plain = node.parent().is_none_or(|p| p.kind() != "decorated_definition");
            let is_async = plain && node.child(0).is_some_and(|c| c.kind() == "async");
            if let Some(name) = node.child_by_field_name("name") {
                *names.entry(text_of(&name, text)).or_insert(true) &= is_async;
            }
        }
        // A fixture or a variable of the same name is another thing.
        "identifier" if is_bound(node) => {
            names.insert(text_of(&node, text), false);
        }
        _ => {}
    });
    calls.into_iter().filter(|(name, _)| names.get(name) == Some(&true)).map(|(_, id)| id).collect()
}

/// The name `said` calls, and its id.
fn called<'s>(said: Node, text: &'s str) -> Option<(&'s str, usize)> {
    let callee = said.child_by_field_name("function").filter(|_| said.kind() == "call")?;
    let name = match callee.kind() {
        "identifier" => callee,
        "attribute" if matches!(text_of(&callee.child_by_field_name("object")?, text), "self" | "cls") => {
            callee.child_by_field_name("attribute")?
        }
        _ => return None,
    };
    Some((text_of(&name, text), said.id()))
}

/// Whether `node` is a parameter's name, or what an assignment binds.
fn is_bound(node: Node) -> bool {
    let is = |of: Node, field| of.child_by_field_name(field).is_some_and(|n| n.id() == node.id());
    node.parent().is_some_and(|p| match p.kind() {
        "parameters" | "typed_parameter" | "pattern_list" | "as_pattern_target" => true,
        "default_parameter" | "typed_default_parameter" => is(p, "name"),
        "assignment" | "for_statement" => is(p, "left"),
        _ => false,
    })
}
