//! The `mutation` capability (see caps.rs): where `tidemark mutate` (#42) may
//! plant the bugs that keep a line's text — a statement that never runs, a
//! re-assignment whose result is dropped (ADR-0002 §2.2) — and how this
//! language spells them. The tree decides what a whole statement is, so the
//! inside of a string or half a call is never wrapped as if it were one; the
//! pack only names its statements and writes the wrapping.
use tree_sitter::Node;

/// What a pack provides for this capability.
pub struct Mutation {
    /// Whether `node` is a whole statement a guard may wrap (`foo();`,
    /// `return x`): not a declaration, whose name the rest would then miss,
    /// not a block head, not an argument that happens to start a line.
    pub statement: fn(Node) -> bool,
    /// The statement's text, made to run never: `if (false) …`.
    pub guard: fn(&str) -> String,
    /// In a statement that is `name = value`, the name and the value.
    pub assignment: for<'t> fn(Node<'t>) -> Option<(Node<'t>, Node<'t>)>,
    /// A value's text as a statement whose result is dropped.
    pub discard: fn(&str) -> String,
}

/// A statement that is a lone string: a docstring or a directive (`"use strict"`), not behaviour.
pub fn lone_string(node: Node, string_kinds: &[&str]) -> bool {
    node.named_child_count() == 1 && node.named_child(0).is_some_and(|c| string_kinds.contains(&c.kind()))
}
