//! The `classes` capability for Julia (see ../classes.rs): a struct is a
//! record, or an exception when it is declared `<: Exception` (or a subtype
//! of `Exception` this file already declared); an `abstract type` is an
//! interface; `@enum` an enum. A Julia method belongs to its generic
//! function, not to a type, so a Julia class has no methods.
use tree_sitter::{Node, Tree};

use super::seams::head;
use crate::lang::classes::{Classes, Declared, Kind};
use crate::lang::seams::bare;
use crate::lang::text::each_node;
use crate::lang::{Span, text_of};

pub(in crate::lang) static CAP: Option<&Classes> = Some(&Classes { classes });

fn classes(tree: &Tree, text: &str) -> Vec<Declared> {
    let mut out: Vec<Declared> = Vec::new();
    each_node(tree, |n| {
        let found = match n.kind() {
            "struct_definition" | "abstract_definition" => typed(&n, text, &out),
            "macrocall_expression" => enumeration(&n, text),
            _ => None,
        };
        out.extend(found);
    });
    out
}

fn typed(node: &Node, text: &str, earlier: &[Declared]) -> Option<Declared> {
    let (name, sup) = head(node, text)?;
    let sup = sup.map(|s| bare(text_of(&s, text)));
    // An abstract subtype of `Exception` is still a family of exceptions.
    let exception = sup
        .as_deref()
        .is_some_and(|s| s == "Exception" || earlier.iter().any(|d| d.kind == Kind::Exception && d.name == s));
    let kind = match (exception, node.kind()) {
        (true, _) => Kind::Exception,
        (false, "abstract_definition") => Kind::Interface,
        _ => Kind::Record,
    };
    Some(Declared { name: text_of(&name, text).to_owned(), kind, span: Span::of(node), signatures: 0 })
}

/// `@enum Color red green`, `@enum Fruit::UInt8 apple`.
fn enumeration(node: &Node, text: &str) -> Option<Declared> {
    let called = node.named_child(0).filter(|m| m.kind() == "macro_identifier")?;
    if text_of(&called, text).trim_start_matches('@') != "enum" {
        return None;
    }
    let mut name = node.named_child(1).filter(|a| a.kind() == "macro_argument_list")?.named_child(0)?;
    if name.kind() == "typed_expression" {
        name = name.named_child(0)?;
    }
    (name.kind() == "identifier").then(|| Declared {
        name: text_of(&name, text).to_owned(),
        kind: Kind::Enum,
        span: Span::of(node),
        signatures: 0,
    })
}
