//! The `classes` capability for JavaScript and TypeScript (see
//! ../classes.rs). A class extending `Error` (or a built-in error, or a class
//! this file already read as one) is an exception; any other class is a
//! class, abstract or not. An interface or object type is a record while it
//! declares fields only, an interface once it declares a method; an `enum` is
//! an enum. A class expression is named by what `const X = class …` binds.
use tree_sitter::{Node, Tree};

use crate::lang::classes::{Classes, Declared, Kind};
use crate::lang::seams::bare;
use crate::lang::text::each_node;
use crate::lang::{Span, text_of};

pub(in crate::lang) static CAP: Option<&Classes> = Some(&Classes { classes });

const ERRORS: &[&str] =
    &["Error", "AggregateError", "EvalError", "RangeError", "ReferenceError", "SyntaxError", "TypeError", "URIError"];

fn classes(tree: &Tree, text: &str) -> Vec<Declared> {
    let mut out: Vec<Declared> = Vec::new();
    each_node(tree, |n| {
        let found = match n.kind() {
            "class_declaration" | "abstract_class_declaration" | "class" => class(&n, text, &out),
            "interface_declaration" => n.child_by_field_name("body").and_then(|b| shape(&n, &b, text)),
            "type_alias_declaration" => {
                n.child_by_field_name("value").filter(|v| v.kind() == "object_type").and_then(|v| shape(&n, &v, text))
            }
            "enum_declaration" => declared(&n, n.child_by_field_name("name"), text, Kind::Enum, 0),
            _ => None,
        };
        out.extend(found);
    });
    out
}

fn declared(node: &Node, name: Option<Node>, text: &str, kind: Kind, signatures: usize) -> Option<Declared> {
    Some(Declared { name: text_of(&name?, text).to_owned(), kind, span: Span::of(node), signatures })
}

fn class(node: &Node, text: &str, earlier: &[Declared]) -> Option<Declared> {
    let name = node.child_by_field_name("name").or_else(|| {
        let binding = node.parent().filter(|p| p.kind() == "variable_declarator")?;
        binding.child_by_field_name("name").filter(|n| n.kind() == "identifier")
    });
    let base = extends(node, text);
    let error = base
        .as_deref()
        .is_some_and(|b| ERRORS.contains(&b) || earlier.iter().any(|d| d.kind == Kind::Exception && d.name == b));
    let kind = if error { Kind::Exception } else { Kind::Class };
    // An abstract method has no body, so no function: counted here.
    let body = node.child_by_field_name("body");
    declared(node, name, text, kind, body.map_or(0, |b| count(&b, "abstract_method_signature")))
}

/// What a class `extends`, bare: `x.HttpError` is `HttpError`.
fn extends(node: &Node, text: &str) -> Option<String> {
    let mut cursor = node.walk();
    let heritage = node.named_children(&mut cursor).find(|c| c.kind() == "class_heritage")?;
    let mut inner = heritage.walk();
    let clause = heritage.named_children(&mut inner).find(|c| c.kind() == "extends_clause");
    // JavaScript's grammar has no clause: the heritage holds the expression.
    let value = match clause {
        Some(clause) => clause.child_by_field_name("value")?,
        None => heritage.named_child(0)?,
    };
    Some(bare(text_of(&value, text)))
}

/// An interface or object type: a record of fields, or an interface once one
/// of its members is a method.
fn shape(node: &Node, body: &Node, text: &str) -> Option<Declared> {
    let methods = count(body, "method_signature");
    let kind = if methods > 0 { Kind::Interface } else { Kind::Record };
    declared(node, node.child_by_field_name("name"), text, kind, methods)
}

fn count(body: &Node, kind: &str) -> usize {
    let mut cursor = body.walk();
    body.named_children(&mut cursor).filter(|m| m.kind() == kind).count()
}
