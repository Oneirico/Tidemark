//! A Python test that a later function of its name replaces before anything
//! collects it (see ../../testing.rs, `Hollow`).
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use regex::Regex;
use tree_sitter::{Node, Tree};

use crate::lang::text::each_node;
use crate::lang::text_of;

/// Decorators known to hand the function back without keeping it anywhere.
/// Any other may register it (`@test()`, `@app.tool`, `@overload`), and what
/// is registered runs whatever its name comes to mean.
static KEEPS_NOTHING: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"^(?:(?:pytest\.)?mark\.|(?:(?:unittest\.)?mock\.)?patch\b|(?:unittest\.)?(?:skip(?:If|Unless)?|expectedFailure)\b|(?:hypothesis\.)?(?:given|settings|example)\b|(?:static|class)method$)",
    )
    .ok()
});

/// The functions that a later statement of their block defines again, by node
/// id. A branch of an `if` or a `try` is another block: only one of its
/// functions may ever be defined. Every block once, whatever its tests: a look
/// from each at all that follows it is quadratic in a file of many (#186).
pub(super) fn replaced(tree: &Tree, text: &str) -> HashSet<usize> {
    let mut out = HashSet::new();
    each_node(tree, |node| {
        if matches!(node.kind(), "module" | "block") && defines_twice(node, text) {
            block(node, text, &mut out);
        }
    });
    out
}

/// Whether two statements of `block` define a function of one name.
fn defines_twice(block: Node, text: &str) -> bool {
    let mut cursor = block.walk();
    let mut seen = HashSet::new();
    let mut names = block.named_children(&mut cursor).filter_map(|s| name_of(function(s)?, text));
    names.any(|name| !seen.insert(name))
}

fn block(block: Node, text: &str, out: &mut HashSet<usize>) {
    // The functions defined so far, by name, that nothing has read since.
    let mut unread: HashMap<&str, usize> = HashMap::new();
    let mut cursor = block.walk();
    for statement in block.named_children(&mut cursor) {
        // Read before it is replaced (`suite.add(test_a)`, `@test_a.register`), it may still run.
        read(statement, text, &mut unread);
        let Some(function) = function(statement) else { continue };
        let Some(name) = name_of(function, text) else { continue };
        out.extend(unread.remove(name));
        if decorators(statement).iter().all(|d| keeps_nothing(*d, text)) {
            unread.insert(name, function.id());
        }
    }
}

/// The function a statement defines, under its decorators or without.
fn function(statement: Node) -> Option<Node> {
    let defined = statement.child_by_field_name("definition").unwrap_or(statement);
    (defined.kind() == "function_definition").then_some(defined)
}

fn name_of<'s>(function: Node, text: &'s str) -> Option<&'s str> {
    function.child_by_field_name("name").map(|n| text_of(&n, text))
}

fn decorators(statement: Node) -> Vec<Node> {
    let mut cursor = statement.walk();
    statement.named_children(&mut cursor).filter(|c| c.kind() == "decorator").collect()
}

fn keeps_nothing(decorator: Node, text: &str) -> bool {
    let written = decorator.named_child(0).map_or("", |e| text_of(&e, text));
    KEEPS_NOTHING.as_ref().is_some_and(|r| r.is_match(written))
}

/// Takes from `unread` what `statement` names where it runs at once: a
/// function's body runs later, when the name already means the later function.
fn read(statement: Node, text: &str, unread: &mut HashMap<&str, usize>) {
    let mut todo = vec![statement];
    while let Some(at) = todo.pop() {
        if at.kind() == "identifier" {
            unread.remove(text_of(&at, text));
        }
        if at.kind() != "function_definition" {
            let mut cursor = at.walk();
            todo.extend(at.named_children(&mut cursor));
        }
    }
}

#[cfg(test)]
mod tests;
