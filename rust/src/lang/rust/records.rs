//! The `records` capability for Rust (see ../records.rs): a struct with
//! named fields, and a constant slice of field-like strings
//! (`const FIELDS: &[&str] = &["a", "b"]`). Rust has no struct inheritance,
//! so a record extends nothing.
use tree_sitter::{Node, Tree};

use crate::lang::records::{Record, Records, constant, names_in, record};
use crate::lang::text::each_node;
use crate::lang::text_of;

pub(in crate::lang) static CAP: Option<&Records> = Some(&Records { records });

fn records(tree: &Tree, text: &str) -> Vec<Record> {
    let mut out = Vec::new();
    each_node(tree, |n| match n.kind() {
        "struct_item" => out.extend(structure(&n, text)),
        "const_item" | "static_item" => out.extend(names(&n, text)),
        _ => {}
    });
    out
}

fn structure(node: &Node, text: &str) -> Option<Record> {
    let name = node.child_by_field_name("name")?;
    let body = node.child_by_field_name("body").filter(|b| b.kind() == "field_declaration_list")?;
    let mut cursor = body.walk();
    let fields: Vec<String> = body
        .named_children(&mut cursor)
        .filter(|f| f.kind() == "field_declaration")
        .filter_map(|f| f.child_by_field_name("name"))
        .map(|n| text_of(&n, text).to_owned())
        .collect();
    Some(record(&name, text, fields, Vec::new()))
}

fn names(node: &Node, text: &str) -> Option<Record> {
    let name = node.child_by_field_name("name").filter(|n| constant(text_of(n, text)))?;
    let mut value = node.child_by_field_name("value")?;
    if value.kind() == "reference_expression" {
        value = value.child_by_field_name("value")?;
    }
    let fields = names_in(&value, text).filter(|_| value.kind() == "array_expression")?;
    Some(Record { list: true, ..record(&name, text, fields, Vec::new()) })
}
