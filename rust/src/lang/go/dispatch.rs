//! The `dispatch` capability for Go (see ../dispatch.rs): `switch` cases and
//! `==` on a string, and `map[string]T{…}` literals keyed by strings.
//!
//! Only strings are tags. Go has no enum: a member is a constant, a name the
//! tree cannot tell from a variable, and `err == io.EOF` compares a sentinel
//! error written exactly as `op == token.ADD` compares a constant. Reading
//! names would join every function checking three sentinel errors into one
//! vocabulary. A type switch picks a type, not a tag.
use tree_sitter::Node;

use crate::lang::dispatch::{Dispatch, Entry, Shape, plain_string};
use crate::lang::text_of;

pub(in crate::lang) static CAP: Option<&Dispatch> = Some(&Dispatch {
    branches: BRANCHES,
    tables: Some(TABLES),
    lookups: LOOKUPS,
    subject,
    tag,
    entries,
    exhaustive: None,
});

/// Every value of every case: `case "a", "b":` is two.
pub(super) const BRANCHES: &str = r#"
(binary_expression left: (_) @subject operator: ["==" "!="] right: (_) @tag)
(binary_expression left: (_) @tag operator: ["==" "!="] right: (_) @subject)
(expression_switch_statement value: (_) @subject (expression_case value: (expression_list (_) @tag)))
"#;

pub(super) const TABLES: &str = "(composite_literal type: (map_type) body: (literal_value)) @table";

pub(super) const LOOKUPS: &str = "(index_expression operand: (_) index: (_) @subject)";

/// The name `node` reads: `file.Lang`, and a getter read as the field it
/// exposes (`n.Kind()` is `n.Kind`), as Go names a getter after its field.
fn subject(node: Node, text: &str) -> Option<String> {
    match node.kind() {
        "identifier" => Some(text_of(&node, text).to_owned()),
        "selector_expression" => {
            let operand = subject(node.child_by_field_name("operand")?, text)?;
            Some(format!("{operand}.{}", text_of(&node.child_by_field_name("field")?, text)))
        }
        "call_expression" => {
            node.child_by_field_name("arguments").filter(|a| a.named_child_count() == 0)?;
            subject(node.child_by_field_name("function").filter(|f| f.kind() == "selector_expression")?, text)
        }
        "parenthesized_expression" => subject(node.named_child(0)?, text),
        "unary_expression" if node.child_by_field_name("operator").is_some_and(|o| o.kind() == "*") => {
            subject(node.child_by_field_name("operand")?, text)
        }
        _ => None,
    }
}

fn tag(node: Node, text: &str) -> Option<String> {
    match node.kind() {
        "interpreted_string_literal" => plain_string(node, text, "interpreted_string_literal_content"),
        "raw_string_literal" => plain_string(node, text, "raw_string_literal_content"),
        _ => None,
    }
}

/// A map literal's entries whose key is a tag.
fn entries(node: Node, text: &str) -> Vec<Entry> {
    let Some(body) = node.child_by_field_name("body") else { return Vec::new() };
    let mut cursor = body.walk();
    body.named_children(&mut cursor)
        .filter(|e| e.kind() == "keyed_element")
        .filter_map(|e| {
            let key = e.child_by_field_name("key").and_then(|k| k.named_child(0)).and_then(|k| tag(k, text))?;
            let value = e.child_by_field_name("value").and_then(|v| v.named_child(0));
            Some(Entry::of(key, value, text, shape))
        })
        .collect()
}

fn shape(node: Node, _text: &str) -> Option<Shape> {
    match node.kind() {
        "interpreted_string_literal" | "raw_string_literal" => Some(Shape::String),
        "int_literal" | "float_literal" | "imaginary_literal" | "rune_literal" => Some(Shape::Number),
        "func_literal" => Some(Shape::Function),
        "true" | "false" | "nil" => Some(Shape::Bool),
        // An untyped element of a map of structs or slices: `{Name: "a"}`.
        "literal_value" => Some(Shape::Object),
        "composite_literal" => match node.child_by_field_name("type").map(|t| t.kind()) {
            Some("slice_type" | "array_type" | "implicit_length_array_type") => Some(Shape::Array),
            _ => Some(Shape::Object),
        },
        _ => None,
    }
}
