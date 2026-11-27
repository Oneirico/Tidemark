//! The `seams` capability for JavaScript and TypeScript (see ../seams.rs).
//! JavaScript declares no abstraction; its classes and calls are read alike.
use tree_sitter::Node;

use crate::lang::seams::{Implements, Seams, implements, parent_is};
use crate::lang::text_of;

pub(in crate::lang) static CAP: Option<&Seams> =
    Some(&Seams { abstraction, implements: implemented, callee, plain, import });

const TOP: &[&str] = &["program", "export_statement"];

fn abstraction<'t>(node: Node<'t>, _: &str) -> Option<Node<'t>> {
    let seam = match node.kind() {
        "interface_declaration" => behaves(&node),
        "abstract_class_declaration" => true,
        _ => false,
    };
    seam.then(|| node.child_by_field_name("name")).flatten()
}

/// Whether an interface declares behaviour: a method, a call signature or a
/// property that is a function. One of fields only is a data shape — a record
/// many values fill, not something one type supplies — however few fill it.
fn behaves(interface: &Node) -> bool {
    let Some(body) = interface.child_by_field_name("body") else { return false };
    let mut cursor = body.walk();
    let found = body.named_children(&mut cursor).any(|member| match member.kind() {
        "method_signature" | "call_signature" | "construct_signature" => true,
        "property_signature" => member
            .child_by_field_name("type")
            .and_then(|t| t.named_child(0))
            .is_some_and(|t| t.kind() == "function_type"),
        _ => false,
    });
    found
}

fn implemented(node: Node, text: &str) -> Vec<Implements> {
    let name = |n: &Node| n.child_by_field_name("name").map_or("", |n| text_of(&n, text));
    let all = |seams: Vec<Node>, by: &str| seams.iter().map(|s| implements(text_of(s, text), by)).collect();
    let objects = |seam: Option<Node>, by: &str| {
        seam.into_iter().map(|s| Implements { object: true, ..implements(text_of(&s, text), by) }).collect()
    };
    match node.kind() {
        "class_declaration" | "abstract_class_declaration" | "class" => all(heritage(&node), name(&node)),
        // An interface built on another is no implementation of it, but the
        // seam is in use: what implements the extension implements it too.
        "interface_declaration" => all(clauses(&node, "extends_type_clause"), name(&node))
            .into_iter()
            .map(|i| Implements { open: true, ..i })
            .collect(),
        // `const fake: Store = { … }`: an object is an implementation too.
        "variable_declarator" => {
            let typed = node.child_by_field_name("type").and_then(|t| t.named_child(0));
            let object = node.child_by_field_name("value").is_some_and(|v| v.kind() == "object");
            objects(typed.filter(|_| object), name(&node))
        }
        "satisfies_expression" => {
            let object = node.named_child(0).is_some_and(|v| v.kind() == "object");
            let by = node.parent().map_or("", |p| name(&p));
            objects(node.named_child(1).filter(|_| object), by)
        }
        "function_declaration" | "function_expression" | "arrow_function" | "method_definition" => {
            let by = if node.kind() == "arrow_function" || node.kind() == "function_expression" {
                node.parent().filter(|d| d.kind() == "variable_declarator").map_or("", |d| name(&d))
            } else {
                name(&node)
            };
            objects(factory(&node), by)
        }
        _ => Vec::new(),
    }
}

/// The type a factory makes: a function typed as returning it that returns
/// an object literal (`function local(): Keys { return { … } }`) is an
/// implementation as a class is. One that returns what it was handed or
/// called for is not: it makes nothing.
fn factory<'t>(function: &Node<'t>) -> Option<Node<'t>> {
    let typed = function.child_by_field_name("return_type").and_then(|t| t.named_child(0))?;
    let body = function.child_by_field_name("body")?;
    let made = if body.kind() == "statement_block" { returns_object(&body) } else { is_object(&body) };
    made.then_some(typed)
}

/// Whether a return in `block`, not in a function nested in it, returns an object literal.
fn returns_object(block: &Node) -> bool {
    let mut cursor = block.walk();
    let kids: Vec<Node> = block.named_children(&mut cursor).collect();
    kids.iter().any(|n| match n.kind() {
        "return_statement" => n.named_child(0).is_some_and(|v| is_object(&v)),
        k if k.contains("function") || k == "class_declaration" || k == "class" => false,
        _ => returns_object(n),
    })
}

fn is_object(value: &Node) -> bool {
    match value.kind() {
        "object" => true,
        "parenthesized_expression" | "as_expression" | "satisfies_expression" => {
            value.named_child(0).is_some_and(|v| is_object(&v))
        }
        _ => false,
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

fn plain<'t>(node: Node<'t>, text: &str) -> Option<Node<'t>> {
    let mut program = node;
    while let Some(up) = program.parent() {
        program = up;
    }
    let guard = node.child_by_field_name("return_type").and_then(|t| t.named_child(0));
    if directed(&program, text) || guard.is_some_and(|g| g.kind().contains("predicate")) {
        return None;
    }
    match node.kind() {
        "function_declaration" | "generator_function_declaration" => parent_is(&node, TOP).then_some(node),
        "arrow_function" | "function_expression" => node
            .parent()
            .filter(|d| d.kind() == "variable_declarator" && d.parent().is_some_and(|l| parent_is(&l, TOP))),
        _ => None,
    }
}

/// Whether the module opens with a directive other than `"use strict"`
/// (`"use server"`): it changes how the module's functions are built and
/// called, as an attribute does, so a function there is no plain wrapper.
fn directed(program: &Node, text: &str) -> bool {
    let mut cursor = program.walk();
    let first = program.named_children(&mut cursor).find(|n| !n.kind().contains("comment"));
    let directive = first.filter(|s| s.kind() == "expression_statement").and_then(|s| s.named_child(0));
    directive
        .filter(|v| v.kind() == "string")
        .is_some_and(|v| text_of(&v, text).trim_matches(['"', '\'']) != "use strict")
}

fn import(node: Node) -> bool {
    node.kind() == "import_statement"
        || (node.kind() == "export_statement" && node.child_by_field_name("source").is_some())
}
