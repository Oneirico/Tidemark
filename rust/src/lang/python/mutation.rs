//! The `mutation` capability for Python (see ../mutation.rs).
use tree_sitter::Node;

use crate::lang::mutation::{Mutation, lone_string};

pub(in crate::lang) static CAP: Option<&Mutation> =
    Some(&Mutation { statement, guard: |s| format!("if False: {s}"), assignment, discard: str::to_owned });

fn statement(node: Node) -> bool {
    matches!(
        node.kind(),
        "expression_statement" | "return_statement" | "raise_statement" | "assert_statement" | "delete_statement"
    ) && !lone_string(node, &["string", "concatenated_string"])
}

/// `x = gate(x)`, `self.x = f(self.x)`; an annotated one (`x: T = …`) declares as well, and is left alone.
fn assignment(node: Node) -> Option<(Node, Node)> {
    let a = node.named_child(0).filter(|a| node.kind() == "expression_statement" && a.kind() == "assignment")?;
    if a.child_by_field_name("type").is_some() {
        return None;
    }
    let name = a.child_by_field_name("left").filter(|l| matches!(l.kind(), "identifier" | "attribute"))?;
    Some((name, a.child_by_field_name("right")?))
}
