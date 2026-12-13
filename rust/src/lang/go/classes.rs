//! The `classes` capability for Go (see ../classes.rs): a struct type is a
//! class when a receiver in the file gives it a method, else a record — as in
//! Rust, nothing marks a struct as only data, so its methods decide (#81). Go
//! satisfies an interface implicitly: no method can be told apart as an
//! interface's, so any method counts. An interface type is an interface, its
//! methods those it lists. A struct's methods are those of every receiver in
//! the file, pointer or value. Any other named type (`type ID int`) is no
//! class.
use std::collections::BTreeSet;

use tree_sitter::Tree;

use super::functions::receiver;
use crate::lang::classes::{Classes, Declared, Kind};
use crate::lang::text::each_node;
use crate::lang::{Span, text_of};

pub(in crate::lang) static CAP: Option<&Classes> = Some(&Classes { classes });

fn classes(tree: &Tree, text: &str) -> Vec<Declared> {
    let mut behaving = BTreeSet::new();
    each_node(tree, |n| {
        if n.kind() == "method_declaration" && n.child_by_field_name("body").is_some() {
            behaving.extend(receiver(n, text));
        }
    });
    let mut out = Vec::new();
    each_node(tree, |n| {
        if n.kind() != "type_spec" {
            return;
        }
        let (Some(name), Some(ty)) = (n.child_by_field_name("name"), n.child_by_field_name("type")) else { return };
        let mut cursor = ty.walk();
        let (kind, signatures) = match ty.kind() {
            "struct_type" if behaving.contains(text_of(&name, text)) => (Kind::Class, 0),
            "struct_type" => (Kind::Record, 0),
            "interface_type" => {
                (Kind::Interface, ty.named_children(&mut cursor).filter(|m| m.kind() == "method_elem").count())
            }
            _ => return,
        };
        out.push(Declared { name: text_of(&name, text).to_owned(), kind, span: Span::of(&n), signatures });
    });
    out
}
