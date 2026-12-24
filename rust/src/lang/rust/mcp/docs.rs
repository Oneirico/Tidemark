//! What is written above a function: its attributes, and the doc comment that
//! `rmcp` sends when the attribute gives no description.
use tree_sitter::Node;

use super::values::{Consts, Said, Source};
use crate::lang::text_of;

/// The outer attributes and comments on `function`, from the first.
fn above(function: Node) -> Vec<Node> {
    let mut out = Vec::new();
    let mut at = function.prev_sibling();
    while let Some(n) = at.filter(|n| matches!(n.kind(), "attribute_item" | "line_comment" | "block_comment")) {
        out.push(n);
        at = n.prev_sibling();
    }
    out.reverse();
    out
}

/// The `attribute` of each `#[…]` on `function`, in order.
pub fn attributes(function: Node) -> Vec<Node> {
    above(function).into_iter().filter(|n| n.kind() == "attribute_item").filter_map(|n| n.named_child(0)).collect()
}

/// `///`, `/** … */` and `#[doc = "…"]`, as the SDK's macros read them: each
/// line trimmed and joined. They drop the empty lines, which stay here: one
/// ends a paragraph for whoever wrote it. A line from elsewhere
/// (`#[doc = include_str!(…)]`) is left out.
pub fn comment(function: Node, source: Source, consts: &Consts) -> Option<Said> {
    let mut lines = Vec::new();
    let mut row = None;
    for node in above(function) {
        let said = if node.kind() == "attribute_item" {
            let attribute =
                node.named_child(0).filter(|a| a.named_child(0).is_some_and(|p| text_of(&p, source.text) == "doc"));
            attribute.and_then(|a| a.child_by_field_name("value")).and_then(|v| consts.said(v, source))
        } else if node.child_by_field_name("outer").is_some() {
            let doc = node.child_by_field_name("doc");
            Some(Said {
                text: doc.map_or("", |d| text_of(&d, source.text)).to_owned(),
                row: source.row.saturating_add(doc.unwrap_or(node).start_position().row),
            })
        } else {
            None
        };
        let Some(said) = said else { continue };
        let line = said.text.trim();
        if !line.is_empty() {
            row = row.or(Some(said.row));
        }
        if row.is_some() {
            lines.push(line.to_owned());
        }
    }
    Some(Said { text: lines.join("\n").trim_end().to_owned(), row: row? })
}

/// Whether `function`'s doc comment is a block with a `*` before every line
/// after its first.
pub fn starred(function: Node, text: &str) -> bool {
    above(function).iter().filter(|n| n.kind() == "block_comment").any(|n| {
        let mut rest = text_of(n, text).lines().skip(1).map(str::trim).filter(|l| !l.is_empty()).peekable();
        rest.peek().is_some() && rest.all(|l| l.starts_with('*'))
    })
}
