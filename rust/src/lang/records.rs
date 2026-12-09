//! The `records` capability (see caps.rs): the data shapes a file declares
//! and the names of their fields (`shapes`). A record is a type whose
//! fields are named where it is declared — a Python class's annotated fields
//! (a dataclass, a `TypedDict`, a pydantic model) and what its `__init__`
//! sets on `self`, a TypeScript interface or object type, a Rust or Julia
//! struct — or a constant that lists field names as strings
//! (`INJECTED_ARGS = ("tenant_id", "run_id")`). The pack reads the tree;
//! the check compares the records.
use tree_sitter::{Node, Tree};

use super::text_of;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    /// As declared: `Injected`, `INJECTED_ARGS`.
    pub name: String,
    /// 0-based.
    pub row: usize,
    /// The field names as written, in order, once each.
    pub fields: Vec<String>,
    /// What it is declared on, bare (`class B(A)`, `interface B extends A`,
    /// `type B = A & {…}`): a record and its own extension share fields by
    /// design.
    pub extends: Vec<String>,
    /// A list of names held in a constant, not a type.
    pub list: bool,
}

pub struct Records {
    /// Every record the file declares, in order.
    pub records: fn(&Tree, &str) -> Vec<Record>,
}

/// A record named by `name`, at `node`, with `fields` (duplicates dropped).
pub(in crate::lang) fn record(name: &Node, text: &str, fields: Vec<String>, extends: Vec<String>) -> Record {
    let mut unique: Vec<String> = Vec::with_capacity(fields.len());
    for f in fields {
        if !f.is_empty() && !unique.contains(&f) {
            unique.push(f);
        }
    }
    Record {
        name: text_of(name, text).to_owned(),
        row: name.start_position().row,
        fields: unique,
        extends,
        list: false,
    }
}

/// Whether `name` is written as a constant: `FIELDS`, `_INJECTED`. A list of
/// strings bound to any other name is data, not a list of field names.
pub fn constant(name: &str) -> bool {
    let bare = name.trim_start_matches('_');
    bare.chars().next().is_some_and(|c| c.is_ascii_uppercase())
        && bare.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

/// The contents of `list`'s named children when every one is a plain string
/// literal that reads as a field name (`"tenant_id"`), else `None`: a list
/// of messages, paths or mixed values is no list of fields.
pub(in crate::lang) fn names_in(list: &Node, text: &str) -> Option<Vec<String>> {
    let mut cursor = list.walk();
    let items: Vec<Node> = list.named_children(&mut cursor).filter(|n| !n.kind().contains("comment")).collect();
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        if !item.kind().starts_with("string") {
            return None;
        }
        let word = text_of(&item, text).trim_matches(|c| matches!(c, '"' | '\'' | '`'));
        let field = word.chars().next().is_some_and(|c| c.is_alphabetic() || c == '_')
            && word.chars().all(|c| c.is_alphanumeric() || c == '_');
        if !field {
            return None;
        }
        out.push(word.to_owned());
    }
    Some(out)
}

#[cfg(test)]
mod tests;
