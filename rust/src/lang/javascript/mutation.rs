//! The `mutation` capability for JavaScript and TypeScript (see ../mutation.rs).
use tree_sitter::Node;

use crate::lang::mutation::{Mutation, lone_string};

pub(in crate::lang) static CAP: Option<&Mutation> = Some(&Mutation {
    statement,
    guard: |s| format!("if (false) {s}"),
    assignment,
    discard: |v| format!("void ({v});"),
});

fn statement(node: Node) -> bool {
    matches!(node.kind(), "expression_statement" | "return_statement" | "throw_statement")
        && !lone_string(node, &["string", "template_string"])
}

/// `x = gate(x);`, `this.x = f(this.x);` — a plain `=`, to a name or a member.
fn assignment(node: Node) -> Option<(Node, Node)> {
    let a =
        node.named_child(0).filter(|a| node.kind() == "expression_statement" && a.kind() == "assignment_expression")?;
    let name = a.child_by_field_name("left").filter(|l| matches!(l.kind(), "identifier" | "member_expression"))?;
    Some((name, a.child_by_field_name("right")?))
}
