//! The `seams` capability for Go (see ../seams.rs): an interface that lists
//! methods, and what implements it. Go satisfies an interface implicitly, and
//! usually from another file or package, so no one node can say so: the pack
//! gives each type its members (`members`) — its methods, the types it embeds,
//! the type it aliases — and the check counts a type whose members, across
//! every Go file, include each method the interface lists. Methods match by
//! name, not signature, and types by bare name across packages: both count
//! more implementations than there are, so the check errs toward silence. An
//! interface built on another, or listing all its methods, counts as many.
//!
//! A compile-time assertion (`var _ Store = (*Memory)(nil)`) names the
//! implementation outright: it counts even when the methods come from a type
//! the tree does not hold. A constraint (`interface{ ~int | ~string }`) or an
//! interface of embedded interfaces only lists no method of its own, so it is
//! no abstraction here.
use tree_sitter::Node;

use super::functions::receiver;
use crate::lang::seams::{Implements, Member, Seams, bare, implements, parent_is};
use crate::lang::text_of;

pub(in crate::lang) static CAP: Option<&Seams> =
    Some(&Seams { abstraction, implements: implemented, callee, plain, import, members: Some(members) });

/// An interface type that lists a method of its own.
fn abstraction<'t>(node: Node<'t>, _: &str) -> Option<Node<'t>> {
    let ty = node.child_by_field_name("type").filter(|t| node.kind() == "type_spec" && t.kind() == "interface_type")?;
    let mut cursor = ty.walk();
    let listed = ty.named_children(&mut cursor).any(|m| m.kind() == "method_elem");
    listed.then(|| node.child_by_field_name("name")).flatten()
}

/// `var _ Store = (*Memory)(nil)`, `= Memory{}`, `= &Memory{}`.
fn implemented(node: Node, text: &str) -> Vec<Implements> {
    let blank = node.child_by_field_name("name").is_some_and(|n| text_of(&n, text) == "_");
    let (Some(seam), Some(values)) = (node.child_by_field_name("type"), node.child_by_field_name("value")) else {
        return Vec::new();
    };
    if node.kind() != "var_spec" || !blank || values.named_child_count() != 1 {
        return Vec::new();
    }
    let by = values.named_child(0).and_then(|v| asserted(v, text));
    by.map(|by| implements(text_of(&seam, text), &by)).into_iter().collect()
}

/// The type a value of an assertion is built of, bare.
fn asserted(value: Node, text: &str) -> Option<String> {
    let mut at = value;
    loop {
        at = match at.kind() {
            "unary_expression" | "parenthesized_expression" | "pointer_type" | "parenthesized_type" => {
                at.child_by_field_name("operand").or_else(|| at.named_child(0))?
            }
            "composite_literal" => at.child_by_field_name("type")?,
            // `(*Memory)(nil)` converts: the type is what is called.
            "call_expression" | "type_conversion_expression" => {
                at.child_by_field_name("function").or_else(|| at.child_by_field_name("type"))?
            }
            "identifier" | "type_identifier" | "qualified_type" | "selector_expression" | "generic_type" => {
                return Some(named(&at, text));
            }
            _ => return None,
        };
    }
}

/// A type as written, bare and without its pointer: `*db.Store[K]` is `Store`.
fn named(node: &Node, text: &str) -> String {
    bare(text_of(node, text).trim_start_matches('*'))
}

fn members(node: Node, text: &str) -> Vec<(String, Member)> {
    let name = |n: &Node| n.child_by_field_name("name").map(|n| text_of(&n, text).to_owned());
    match node.kind() {
        "method_declaration" => {
            let (Some(owner), Some(method)) = (receiver(node, text), name(&node)) else { return Vec::new() };
            vec![(owner, Member::Method(method))]
        }
        "type_alias" => match (name(&node), node.child_by_field_name("type")) {
            (Some(alias), Some(ty)) => vec![(alias, Member::Embeds(named(&ty, text)))],
            _ => Vec::new(),
        },
        "type_spec" => match (name(&node), node.child_by_field_name("type")) {
            (Some(owner), Some(ty)) => own(&ty, text).into_iter().map(|m| (owner.clone(), m)).collect(),
            _ => Vec::new(),
        },
        _ => Vec::new(),
    }
}

/// What a struct embeds, and what an interface lists and embeds. A union or
/// an approximation (`~int | string`) constrains a type argument; it gives
/// no method.
fn own(ty: &Node, text: &str) -> Vec<Member> {
    let mut out = Vec::new();
    let body = match ty.kind() {
        "struct_type" => ty.named_child(0),
        "interface_type" => Some(*ty),
        _ => None,
    };
    let Some(body) = body else { return out };
    let mut cursor = body.walk();
    for item in body.named_children(&mut cursor) {
        match item.kind() {
            "method_elem" => {
                out.extend(item.child_by_field_name("name").map(|n| Member::Method(text_of(&n, text).to_owned())))
            }
            "type_elem" if item.named_child_count() == 1 => out.extend(
                item.named_child(0).filter(|t| t.kind() != "negated_type").map(|t| Member::Embeds(named(&t, text))),
            ),
            "field_declaration" if item.child_by_field_name("name").is_none() => {
                out.extend(item.child_by_field_name("type").map(|t| Member::Embeds(named(&t, text))));
            }
            _ => {}
        }
    }
    out
}

fn callee<'t>(node: Node<'t>, _: &str) -> Option<Node<'t>> {
    let function = node.child_by_field_name("function").filter(|_| node.kind() == "call_expression")?;
    // `pkg.F(x)` and `s.m(x)` call the name selected.
    let selected = function.child_by_field_name("field").filter(|_| function.kind() == "selector_expression");
    selected.or_else(|| (function.kind() == "identifier").then_some(function))
}

/// A `//go:` directive above a function (`//go:noinline`, `//go:linkname`)
/// tells the compiler how to build it.
fn plain<'t>(node: Node<'t>, text: &str) -> Option<Node<'t>> {
    let directed = node.prev_sibling().is_some_and(|s| s.kind() == "comment" && text_of(&s, text).starts_with("//go:"));
    (node.kind() == "function_declaration" && parent_is(&node, &["source_file"]) && !directed).then_some(node)
}

fn import(node: Node) -> bool {
    node.kind() == "import_declaration"
}
