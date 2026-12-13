//! The `literals` capability (see caps.rs): the string literals, and the
//! objects built only of literals, that a program writes as values
//! (`literals`). The pack says which of them are values a rule could own, and
//! leaves out the rest — docstrings, interpolated strings, a log call's or a
//! format's message, import paths, type annotations, keys, tests written in a
//! production file. The check normalises them and counts them across files.
use tree_sitter::{Node, Tree};

/// A literal value, as written; the check normalises it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    /// A string's contents, between its delimiters, escapes as written.
    Text(String),
    /// A number, a boolean or a null, as written: `400`, `True`, `None`, `null`.
    Atom(String),
    /// A list, array or tuple of literals.
    List(Vec<Value>),
    /// A dictionary or object of literals: each key's text, unquoted, and its value.
    Map(Vec<(String, Value)>),
}

/// A literal, at its 0-based row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub value: Value,
    pub row: usize,
}

pub struct Literals {
    /// Every literal the file writes as a value, in order. An object of
    /// literals is one, and the strings inside it are not counted again.
    pub found: fn(&Tree, &str) -> Vec<Found>,
}

/// What a pack makes of one node.
pub enum Seen {
    /// A literal: recorded, and not entered.
    Literal(Value),
    /// Not a value a rule could own (a docstring, a log message, an import
    /// path), and nothing under it is either.
    Skip,
    /// Not a literal itself; what is under it may be.
    Enter,
}

/// Every literal under `tree`'s root, as `judge` sees each node, in order.
pub fn walk(tree: &Tree, text: &str, judge: impl Fn(Node, &str) -> Seen) -> Vec<Found> {
    let mut out = Vec::new();
    let mut stack = vec![tree.root_node()];
    while let Some(node) = stack.pop() {
        match judge(node, text) {
            Seen::Literal(value) => out.push(Found { value, row: node.start_position().row }),
            Seen::Skip => {}
            Seen::Enter => {
                let mut cursor = node.walk();
                let children: Vec<Node> = node.named_children(&mut cursor).collect();
                stack.extend(children.into_iter().rev());
            }
        }
    }
    out
}

/// The node `node` is the value of, through parentheses: what a string is an
/// argument, an operand or a key of.
pub fn holder<'t>(node: &Node<'t>) -> Option<Node<'t>> {
    let mut at = node.parent();
    while let Some(n) = at.filter(|n| n.kind() == "parenthesized_expression") {
        at = n.parent();
    }
    at
}

/// The call `node` is a direct argument of, if any.
pub fn call_of<'t>(node: &Node<'t>, arguments: &str) -> Option<Node<'t>> {
    holder(node).filter(|h| h.kind() == arguments).and_then(|a| a.parent())
}

/// The named children of `node`, comments left out.
pub fn items<'t>(node: &Node<'t>) -> Vec<Node<'t>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor).filter(|c| !c.kind().contains("comment")).collect()
}

/// Every item of `node` as a literal, or none if one is not.
pub fn all<'t>(node: &Node<'t>, text: &str, value: impl Fn(Node<'t>, &str) -> Option<Value>) -> Option<Vec<Value>> {
    items(node).into_iter().map(|n| value(n, text)).collect()
}

/// A map of literals: each entry of `node` a pair whose key `key` names and
/// whose value `value` reads; none if one is not.
pub fn map_of(
    node: Node,
    text: &str,
    key: fn(Node, &str) -> Option<String>,
    value: fn(Node, &str) -> Option<Value>,
) -> Option<Value> {
    let mut entries = Vec::new();
    for pair in items(&node) {
        let k = pair.child_by_field_name("key").filter(|_| pair.kind() == "pair")?;
        entries.push((key(k, text)?, value(pair.child_by_field_name("value")?, text)?));
    }
    Some(Value::Map(entries))
}

#[cfg(test)]
mod tests;
