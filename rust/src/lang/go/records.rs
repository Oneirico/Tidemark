//! The `records` capability for Go (see ../records.rs): a struct type, its
//! fields by name (`A, B int` is two), and what it embeds as what it extends —
//! an embedded struct's fields are promoted, so the two share them by design.
//! A list of field names is a package-level `var` of a slice of strings
//! (`var injectedArgs = []string{"tenant_id"}`): Go cannot hold a slice in a
//! `const`, and writes a constant's name in camel case, so the package level
//! stands for the constant and the check's list words (`…Args`, `…Keys`) for
//! the name.
use tree_sitter::{Node, Tree};

use crate::lang::records::{Record, Records, record};
use crate::lang::seams::bare;
use crate::lang::text::{each_node, inside};
use crate::lang::text_of;

pub(in crate::lang) static CAP: Option<&Records> = Some(&Records { records });

fn records(tree: &Tree, text: &str) -> Vec<Record> {
    let mut out = Vec::new();
    each_node(tree, |n| match n.kind() {
        "type_spec" => out.extend(structure(&n, text)),
        "var_spec" => out.extend(names(&n, text)),
        _ => {}
    });
    out
}

fn structure(node: &Node, text: &str) -> Option<Record> {
    let name = node.child_by_field_name("name")?;
    let body = node.child_by_field_name("type").filter(|t| t.kind() == "struct_type")?.named_child(0)?;
    let (mut fields, mut extends) = (Vec::new(), Vec::new());
    let mut cursor = body.walk();
    for declared in body.named_children(&mut cursor).filter(|f| f.kind() == "field_declaration") {
        let mut names = declared.walk();
        let named: Vec<String> =
            declared.children_by_field_name("name", &mut names).map(|n| text_of(&n, text).to_owned()).collect();
        if named.is_empty() {
            let embedded =
                declared.child_by_field_name("type").map(|t| bare(text_of(&t, text).trim_start_matches('*')));
            extends.extend(embedded);
        }
        fields.extend(named);
    }
    Some(record(&name, text, fields, extends))
}

/// A package-level `var Name = []string{"a", "b"}`, one name to one value.
fn names(node: &Node, text: &str) -> Option<Record> {
    let mut declaration = node.parent();
    if declaration.is_some_and(|d| d.kind() == "var_spec_list") {
        declaration = declaration.and_then(|d| d.parent());
    }
    let top = declaration.and_then(|d| d.parent()).is_some_and(|p| p.kind() == "source_file");
    let mut cursor = node.walk();
    let declared: Vec<Node> = node.children_by_field_name("name", &mut cursor).collect();
    let [name] = declared.as_slice() else { return None };
    let values = node.child_by_field_name("value").filter(|v| top && v.named_child_count() == 1)?;
    let list = values.named_child(0).filter(|v| v.kind() == "composite_literal")?;
    list.child_by_field_name("type")
        .filter(|t| matches!(t.kind(), "slice_type" | "array_type" | "implicit_length_array_type"))?;
    let fields = strings(&list.child_by_field_name("body")?, text)?;
    Some(Record { list: true, ..record(name, text, fields, Vec::new()) })
}

/// Each element of `body` when every one is a string that reads as a field
/// name, else none: a list of messages or paths is no list of fields.
fn strings(body: &Node, text: &str) -> Option<Vec<String>> {
    let mut cursor = body.walk();
    let elements: Vec<Node> = body.named_children(&mut cursor).filter(|n| n.kind() != "comment").collect();
    let mut out = Vec::with_capacity(elements.len());
    for element in elements {
        let s = element
            .named_child(0)
            .filter(|s| element.kind() == "literal_element" && s.kind().ends_with("string_literal"))?;
        let (from, to) = inside(&s, 1, 1)?;
        let word = text.get(from..to)?;
        let field = word.chars().next().is_some_and(|c| c.is_alphabetic() || c == '_')
            && word.chars().all(|c| c.is_alphanumeric() || c == '_');
        out.push(field.then(|| word.to_owned())?);
    }
    Some(out)
}
