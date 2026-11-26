//! The `mutation` capability for Julia (see ../mutation.rs). Julia has no
//! statement node: a statement is an expression directly inside a body.
use tree_sitter::Node;

use crate::lang::mutation::Mutation;

pub(in crate::lang) static CAP: Option<&Mutation> =
    Some(&Mutation { statement, guard: |s| format!("false && ({s})"), assignment, discard: str::to_owned });

// What holds statements; a `const`, a macro call or a block head is not one.
const BODIES: &[&str] = &[
    "source_file",
    "function_definition",
    "macro_definition",
    "module_definition",
    "compound_statement",
    "let_statement",
    "if_statement",
    "elseif_clause",
    "else_clause",
    "for_statement",
    "while_statement",
    "try_statement",
    "catch_clause",
    "finally_clause",
    "do_clause",
    "block",
];

fn statement(node: Node) -> bool {
    matches!(node.kind(), "call_expression" | "assignment" | "compound_assignment_expression" | "return_statement")
        && node.parent().is_some_and(|p| BODIES.contains(&p.kind()))
}

/// `x = f(x)`, `s.x = f(s.x)`.
fn assignment(node: Node) -> Option<(Node, Node)> {
    if node.kind() != "assignment" || node.named_child_count() != 3 {
        return None;
    }
    let name = node.named_child(0).filter(|l| matches!(l.kind(), "identifier" | "field_expression"))?;
    Some((name, node.named_child(2)?))
}
