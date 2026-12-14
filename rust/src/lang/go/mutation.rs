//! The `mutation` capability for Go (see ../mutation.rs). Go refuses what other
//! languages run, so a mutant here must still compile, or it tells nothing:
//!
//!   - a declaration (`x := f()`, `var x = f()`) is never guarded: the names it
//!     declares would be undefined below. A statement that declares nothing
//!     keeps every name and import it reads in use — Go counts a use inside
//!     `if false { … }` — so nothing becomes "declared and not used";
//!   - a `return` or `panic` that may be what ends a function with results is
//!     left alone: guarded, the function is "missing return". It is guarded
//!     where it cannot be: in a function with no results, before more
//!     statements, or in the body of an `if` with no `else` (never a
//!     terminating statement, whatever its body);
//!   - a dropped value is assigned to `_`: a value that is not a call is no
//!     statement in Go.
use tree_sitter::Node;

use crate::lang::mutation::Mutation;

pub(in crate::lang) static CAP: Option<&Mutation> = Some(&Mutation {
    statement,
    guard: |s| format!("if false {{ {s} }}"),
    assignment,
    discard: |v| format!("_ = {v}"),
});

fn statement(node: Node) -> bool {
    let kind = node.kind();
    let simple = matches!(
        kind,
        "expression_statement"
            | "assignment_statement"
            | "inc_statement"
            | "dec_statement"
            | "send_statement"
            | "go_statement"
            | "defer_statement"
    );
    // Directly in a list of statements: not an `if`'s initializer, a `for`'s
    // post statement or a `select` case's communication.
    let listed = node.parent().is_some_and(|p| p.kind() == "statement_list");
    listed && (simple || kind == "return_statement") && (!ends(node) || cannot_terminate(node))
}

/// A `return`, or a call of `panic`: what may be a function's terminating statement.
fn ends(node: Node) -> bool {
    match node.kind() {
        "return_statement" => true,
        // The capability sees the tree, not the text, so any plain five-byte
        // name called stands for `panic`: a few calls left unguarded, never a
        // mutant that does not compile.
        "expression_statement" => node
            .named_child(0)
            .filter(|c| c.kind() == "call_expression")
            .and_then(|c| c.child_by_field_name("function"))
            .is_some_and(|f| f.kind() == "identifier" && f.end_byte().saturating_sub(f.start_byte()) == 5),
        _ => false,
    }
}

/// Whether guarding `node` leaves Go's terminating-statement rule as it was.
fn cannot_terminate(node: Node) -> bool {
    let Some(list) = node.parent() else { return false };
    let mut next = node.next_named_sibling();
    while next.is_some_and(|n| n.kind() == "comment") {
        next = next.and_then(|n| n.next_named_sibling());
    }
    if next.is_some() || !has_results(node) {
        return true;
    }
    let block = list.parent().filter(|b| b.kind() == "block");
    let head = block.and_then(|b| b.parent()).filter(|h| h.kind() == "if_statement");
    head.is_some_and(|h| {
        h.child_by_field_name("alternative").is_none() && h.child_by_field_name("consequence") == block
    })
}

/// Whether the function `node` is in declares results.
fn has_results(node: Node) -> bool {
    let mut at = node.parent();
    while let Some(n) = at {
        if matches!(n.kind(), "function_declaration" | "method_declaration" | "func_literal") {
            return n.child_by_field_name("result").is_some();
        }
        at = n.parent();
    }
    true
}

/// `x = gate(x)`, `s.x = f(s.x)`: one name, a plain `=`. `x += 1` and
/// `a, b = f(a)` are not one name given one value.
fn assignment(node: Node) -> Option<(Node, Node)> {
    if node.kind() != "assignment_statement" || node.child_by_field_name("operator")?.kind() != "=" {
        return None;
    }
    let name =
        one(node.child_by_field_name("left")?).filter(|l| matches!(l.kind(), "identifier" | "selector_expression"))?;
    Some((name, one(node.child_by_field_name("right")?)?))
}

/// The one expression of a list that holds one.
fn one(list: Node) -> Option<Node> {
    if list.named_child_count() == 1 { list.named_child(0) } else { None }
}
