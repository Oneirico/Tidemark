//! The `functions` capability: where each function begins and ends, its name
//! and how many parameters it declares, from the tree.
use tree_sitter::{Node, Tree};

use super::{Pack, Span};

/// What a function is called when nothing names it: a callback, a lambda.
pub const ANONYMOUS: &str = "<anonymous>";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Function {
    /// As written: `load`, `Base.show`, `Store.get`; `<anonymous>` when unnamed.
    pub name: String,
    /// The class, `impl` type or receiver this function is a method of
    /// (`impl Trait for Type` is `Type`); `None` for a free function, a nested
    /// one, or a language without methods. Beside the name, never in it: the
    /// name is what findings are keyed by (#69).
    pub owner: Option<String>,
    /// The whole definition.
    pub span: Span,
    /// What runs: the block, or the expression of an expression body.
    pub body: Span,
    pub params: usize,
}

pub struct Functions {
    /// The function `node` is, if it is one. Called on every node of the tree.
    pub describe: fn(Node, &str) -> Option<Function>,
}

/// Every function in `tree`, outermost first, in source order. Nested
/// functions are listed as well as the functions holding them.
pub fn functions_of(pack: &Pack, tree: &Tree, text: &str) -> Vec<Function> {
    let Some(cap) = pack.caps.functions else { return Vec::new() };
    let mut out = Vec::new();
    let mut cursor = tree.walk();
    loop {
        if let Some(f) = (cap.describe)(cursor.node(), text) {
            out.push(f);
        }
        if cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return out;
            }
        }
    }
}

/// The named children of `node` that are not comments: a parameter list's
/// parameters.
pub fn count_named(node: Option<Node>) -> usize {
    let Some(node) = node else { return 0 };
    let mut cursor = node.walk();
    node.named_children(&mut cursor).filter(|c| !c.kind().contains("comment")).count()
}

/// A span from the end of `from` to the end of `node`: a body with no node of
/// its own (Julia's `function … end`).
pub fn rest_of(node: &Node, from: &Node) -> Span {
    Span {
        start_byte: from.end_byte(),
        end_byte: node.end_byte(),
        start_line: from.end_position().row,
        end_line: node.end_position().row,
    }
}

/// The last named child of `node`.
pub fn last_named<'t>(node: &Node<'t>) -> Option<Node<'t>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor).last()
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_owner;
