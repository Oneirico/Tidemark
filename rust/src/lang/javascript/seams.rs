//! The `seams` capability for JavaScript and TypeScript (see ../seams.rs).
//! JavaScript declares no abstraction; its classes and calls are read alike.
use tree_sitter::Node;

use crate::lang::seams::{Implements, Seams, implements, parent_is};
use crate::lang::text_of;

pub(in crate::lang) static CAP: Option<&Seams> =
    Some(&Seams { abstraction, implements: implemented, callee, plain, import });

const TOP: &[&str] = &["program", "export_statement"];

fn abstraction<'t>(node: Node<'t>, _: &str) -> Option<Node<'t>> {
    matches!(node.kind(), "interface_declaration" | "abstract_class_declaration")
        .then(|| node.child_by_field_name("name"))
        .flatten()
}

fn implemented(node: Node, text: &str) -> Vec<Implements> {
    let name = |n: &Node| n.child_by_field_name("name").map_or("", |n| text_of(&n, text));
    let all = |seams: Vec<Node>, by: &str| seams.iter().map(|s| implements(text_of(s, text), by)).collect();
    match node.kind() {
        "class_declaration" | "abstract_class_declaration" | "class" => all(heritage(&node), name(&node)),
        "interface_declaration" => all(clauses(&node, "extends_type_clause"), name(&node)),
        // `const fake: Store = { … }`: an object is an implementation too.
        "variable_declarator" => {
            let typed = node.child_by_field_name("type").and_then(|t| t.named_child(0));
            let object = node.child_by_field_name("value").is_some_and(|v| v.kind() == "object");
            all(typed.filter(|_| object).into_iter().collect(), name(&node))
        }
        "satisfies_expression" => {
            let object = node.named_child(0).is_some_and(|v| v.kind() == "object");
            let by = node.parent().map_or("", |p| name(&p));
            all(node.named_child(1).filter(|_| object).into_iter().collect(), by)
        }
        _ => Vec::new(),
    }
}

/// What a class extends and implements.
fn heritage<'t>(class: &Node<'t>) -> Vec<Node<'t>> {
    let mut out = Vec::new();
    for clause in clauses(class, "class_heritage") {
        match clause.kind() {
            "extends_clause" => out.extend(clause.child_by_field_name("value")),
            "implements_clause" => out.extend(clauses(&clause, "")),
            // JavaScript: `class C extends A` has no clause node.
            _ => out.push(clause),
        }
    }
    out
}

/// The named children of the children of `node` of `kind` (of `node` itself for "").
fn clauses<'t>(node: &Node<'t>, kind: &str) -> Vec<Node<'t>> {
    let mut cursor = node.walk();
    let holders: Vec<Node<'t>> = if kind.is_empty() {
        vec![*node]
    } else {
        node.named_children(&mut cursor).filter(|c| c.kind() == kind).collect()
    };
    let mut out = Vec::new();
    for holder in holders {
        let mut inner = holder.walk();
        out.extend(holder.named_children(&mut inner));
    }
    out
}

fn callee<'t>(node: Node<'t>, _: &str) -> Option<Node<'t>> {
    let function = (node.kind() == "call_expression").then(|| node.child_by_field_name("function")).flatten()?;
    match function.kind() {
        "identifier" => Some(function),
        "member_expression" => function.child_by_field_name("property"),
        _ => None,
    }
}

fn plain(node: Node) -> Option<Node> {
    match node.kind() {
        "function_declaration" | "generator_function_declaration" => parent_is(&node, TOP).then_some(node),
        "arrow_function" | "function_expression" => node
            .parent()
            .filter(|d| d.kind() == "variable_declarator" && d.parent().is_some_and(|l| parent_is(&l, TOP))),
        _ => None,
    }
}

fn import(node: Node) -> bool {
    node.kind() == "import_statement"
        || (node.kind() == "export_statement" && node.child_by_field_name("source").is_some())
}
