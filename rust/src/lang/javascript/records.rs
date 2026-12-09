//! The `records` capability for JavaScript and TypeScript (see
//! ../records.rs). A record is an interface or a type alias of an object
//! type, its fields its property signatures — a method is behaviour, not a
//! field — and what it extends: an interface's `extends`, the other members
//! of an intersection (`type B = A & { … }`). A list of names is a constant
//! bound to an array of field-like strings (`const FIELDS = ["a", "b"] as
//! const`). JavaScript declares no types; only its lists are read.
use tree_sitter::{Node, Tree};

use crate::lang::records::{Record, Records, constant, names_in, record};
use crate::lang::seams::bare;
use crate::lang::text::each_node;
use crate::lang::text_of;

pub(in crate::lang) static CAP: Option<&Records> = Some(&Records { records });

fn records(tree: &Tree, text: &str) -> Vec<Record> {
    let mut out = Vec::new();
    each_node(tree, |n| match n.kind() {
        "interface_declaration" => out.extend(interface(&n, text)),
        "type_alias_declaration" => out.extend(alias(&n, text)),
        "variable_declarator" => out.extend(names(&n, text)),
        _ => {}
    });
    out
}

fn interface(node: &Node, text: &str) -> Option<Record> {
    let name = node.child_by_field_name("name")?;
    let body = node.child_by_field_name("body")?;
    let mut extends = Vec::new();
    let mut cursor = node.walk();
    for clause in node.named_children(&mut cursor).filter(|c| c.kind() == "extends_type_clause") {
        let mut inner = clause.walk();
        extends.extend(clause.named_children(&mut inner).map(|t| bare(text_of(&t, text))));
    }
    Some(record(&name, text, properties(&body, text), extends))
}

/// `type T = { … }` or `type T = A & { … }`; any other alias is no record.
fn alias(node: &Node, text: &str) -> Option<Record> {
    let name = node.child_by_field_name("name")?;
    let value = node.child_by_field_name("value")?;
    let (mut fields, mut extends) = (Vec::new(), Vec::new());
    let mut parts = vec![value];
    let mut objects = 0;
    while let Some(part) = parts.pop() {
        match part.kind() {
            "object_type" => {
                objects += 1;
                fields.extend(properties(&part, text));
            }
            "intersection_type" => {
                let mut cursor = part.walk();
                let members: Vec<Node> = part.named_children(&mut cursor).collect();
                // Reversed onto the stack, so fields keep the order they are written in.
                parts.extend(members.into_iter().rev());
            }
            "type_identifier" | "generic_type" | "nested_type_identifier" => extends.push(bare(text_of(&part, text))),
            _ => return None,
        }
    }
    (objects > 0).then(|| record(&name, text, fields, extends))
}

/// The names of the property signatures directly in `body`.
fn properties(body: &Node, text: &str) -> Vec<String> {
    let mut cursor = body.walk();
    let members: Vec<Node> = body.named_children(&mut cursor).filter(|m| m.kind() == "property_signature").collect();
    members
        .iter()
        .filter_map(|m| m.child_by_field_name("name"))
        .map(|n| text_of(&n, text).trim_matches(|c| matches!(c, '"' | '\'')).to_owned())
        .collect()
}

/// `const FIELDS = ["a", "b"]`, with or without `as const`.
fn names(node: &Node, text: &str) -> Option<Record> {
    let name = node.child_by_field_name("name").filter(|n| n.kind() == "identifier")?;
    if !constant(text_of(&name, text)) {
        return None;
    }
    let mut value = node.child_by_field_name("value")?;
    while matches!(value.kind(), "as_expression" | "satisfies_expression" | "parenthesized_expression") {
        value = value.named_child(0)?;
    }
    let fields = names_in(&value, text).filter(|_| value.kind() == "array")?;
    Some(Record { list: true, ..record(&name, text, fields, Vec::new()) })
}
