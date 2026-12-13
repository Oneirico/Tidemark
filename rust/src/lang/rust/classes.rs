//! The `classes` capability for Rust (see ../classes.rs): a struct or union
//! is a record, an enum an enum, a trait an interface. Methods are those of
//! every `impl` for the type in the file; a trait's are its default methods
//! and the `fn` signatures it requires.
use tree_sitter::Tree;

use crate::lang::classes::{Classes, Declared, Kind};
use crate::lang::text::each_node;
use crate::lang::{Span, text_of};

pub(in crate::lang) static CAP: Option<&Classes> = Some(&Classes { classes });

fn classes(tree: &Tree, text: &str) -> Vec<Declared> {
    let mut out = Vec::new();
    each_node(tree, |n| {
        let kind = match n.kind() {
            "struct_item" | "union_item" => Kind::Record,
            "enum_item" => Kind::Enum,
            "trait_item" => Kind::Interface,
            _ => return,
        };
        let Some(name) = n.child_by_field_name("name") else { return };
        let signatures = n.child_by_field_name("body").filter(|_| kind == Kind::Interface).map_or(0, |body| {
            let mut cursor = body.walk();
            body.named_children(&mut cursor).filter(|i| i.kind() == "function_signature_item").count()
        });
        out.push(Declared { name: text_of(&name, text).to_owned(), kind, span: Span::of(&n), signatures });
    });
    out
}
