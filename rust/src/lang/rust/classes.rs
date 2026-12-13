//! The `classes` capability for Rust (see ../classes.rs): a struct or union
//! is a class when an inherent `impl` in the file gives it a method, else a
//! record; an enum is an enum, a trait an interface. Rust has no mark that
//! says "only data" — `@dataclass` has none to copy — so behaviour of its own
//! is what tells a class from a bag of fields (#81). A trait impl (`Display`,
//! `From`) says how a value is used, not what it does: it leaves a record a
//! record. Methods are those of every `impl` for the type in the file; a
//! trait's are its default methods and the `fn` signatures it requires.
use std::collections::BTreeSet;

use tree_sitter::{Node, Tree};

use super::functions::owner;
use crate::lang::classes::{Classes, Declared, Kind};
use crate::lang::text::each_node;
use crate::lang::{Span, text_of};

pub(in crate::lang) static CAP: Option<&Classes> = Some(&Classes { classes });

fn classes(tree: &Tree, text: &str) -> Vec<Declared> {
    let mut behaving = BTreeSet::new();
    each_node(tree, |n| {
        if let Some(owner) = inherent_method(n, text) {
            behaving.insert(owner);
        }
    });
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
        let name = text_of(&name, text).to_owned();
        let kind = if kind == Kind::Record && behaving.contains(&name) { Kind::Class } else { kind };
        out.push(Declared { name, kind, span: Span::of(&n), signatures });
    });
    out
}

/// The type a `fn` with a body in an `impl Type` — no trait — is a method of.
fn inherent_method(node: Node, text: &str) -> Option<String> {
    if node.kind() != "function_item" || node.child_by_field_name("body").is_none() {
        return None;
    }
    let block = node.parent()?.parent()?;
    if block.kind() != "impl_item" || block.child_by_field_name("trait").is_some() {
        return None;
    }
    owner(node, text)
}
