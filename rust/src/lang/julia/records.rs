//! The `records` capability for Julia (see ../records.rs): a struct and its
//! fields, typed (`a::Int`) or not, and the abstract type it is declared `<:`.
use tree_sitter::{Node, Tree};

use super::seams::head;
use crate::lang::records::{Record, Records, record};
use crate::lang::seams::bare;
use crate::lang::text::each_node;
use crate::lang::text_of;

pub(in crate::lang) static CAP: Option<&Records> = Some(&Records { records });

fn records(tree: &Tree, text: &str) -> Vec<Record> {
    let mut out = Vec::new();
    each_node(tree, |n| {
        if n.kind() == "struct_definition" {
            out.extend(structure(&n, text));
        }
    });
    out
}

fn structure(node: &Node, text: &str) -> Option<Record> {
    let (name, sup) = head(node, text)?;
    let mut cursor = node.walk();
    let fields: Vec<String> = node
        .named_children(&mut cursor)
        .filter_map(|f| match f.kind() {
            "identifier" => Some(f),
            "typed_expression" => f.named_child(0).filter(|n| n.kind() == "identifier"),
            _ => None,
        })
        .map(|n| text_of(&n, text).to_owned())
        .collect();
    let extends = sup.map(|s| bare(text_of(&s, text))).into_iter().collect();
    Some(record(&name, text, fields, extends))
}
