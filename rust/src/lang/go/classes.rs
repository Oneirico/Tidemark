//! The `classes` capability for Go (see ../classes.rs): a struct type is a
//! record, an interface type an interface, its methods those it lists. A
//! struct's methods are those of every receiver in the file, pointer or
//! value. Any other named type (`type ID int`) is no class.
use tree_sitter::Tree;

use crate::lang::classes::{Classes, Declared, Kind};
use crate::lang::text::each_node;
use crate::lang::{Span, text_of};

pub(in crate::lang) static CAP: Option<&Classes> = Some(&Classes { classes });

fn classes(tree: &Tree, text: &str) -> Vec<Declared> {
    let mut out = Vec::new();
    each_node(tree, |n| {
        if n.kind() != "type_spec" {
            return;
        }
        let (Some(name), Some(ty)) = (n.child_by_field_name("name"), n.child_by_field_name("type")) else { return };
        let mut cursor = ty.walk();
        let (kind, signatures) = match ty.kind() {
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
