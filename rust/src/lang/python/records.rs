//! The `records` capability for Python (see ../records.rs). A class's fields
//! are its annotated class-level names — what a dataclass, `TypedDict`,
//! `NamedTuple`, pydantic model or attrs class declares — and the names its
//! `__init__` sets on `self`; a `ClassVar` is the class's, not a field. A
//! list of names is a module-level constant bound to a tuple, list or set of
//! field-like strings; `__all__` lists exports, not fields.
use tree_sitter::{Node, Tree};

use crate::lang::records::{Record, Records, constant, names_in, record};
use crate::lang::seams::bare;
use crate::lang::text::each_node;
use crate::lang::text_of;

pub(in crate::lang) static CAP: Option<&Records> = Some(&Records { records });

fn records(tree: &Tree, text: &str) -> Vec<Record> {
    let mut out = Vec::new();
    each_node(tree, |n| match n.kind() {
        "class_definition" if !nested(&n) => out.extend(class(&n, text)),
        "assignment" => out.extend(names(&n, text)),
        _ => {}
    });
    out
}

/// Inside a class or a function: an inner `Config` or `Meta` configures its
/// holder, and a class built in a function is that function's detail.
fn nested(node: &Node) -> bool {
    let mut at = node.parent();
    while let Some(n) = at {
        if matches!(n.kind(), "class_definition" | "function_definition") {
            return true;
        }
        at = n.parent();
    }
    false
}

fn class(node: &Node, text: &str) -> Option<Record> {
    let name = node.child_by_field_name("name")?;
    let body = node.child_by_field_name("body")?;
    let mut fields = Vec::new();
    let mut cursor = body.walk();
    for statement in body.named_children(&mut cursor) {
        match statement.kind() {
            "expression_statement" => fields.extend(annotated(&statement, text)),
            "function_definition" => fields.extend(init(&statement, text)),
            "decorated_definition" => {
                fields.extend(statement.child_by_field_name("definition").map(|d| init(&d, text)).unwrap_or_default());
            }
            _ => {}
        }
    }
    let extends = node.child_by_field_name("superclasses").map_or_else(Vec::new, |list| {
        let mut cursor = list.walk();
        let bases: Vec<Node> = list.named_children(&mut cursor).collect();
        bases
            .iter()
            .filter(|b| matches!(b.kind(), "identifier" | "attribute" | "subscript"))
            .map(|b| bare(text_of(b, text)))
            .collect()
    });
    Some(record(&name, text, fields, extends))
}

/// `x: int` or `x: int = 0` at the class's top level.
fn annotated(statement: &Node, text: &str) -> Option<String> {
    let assignment = statement.named_child(0).filter(|a| a.kind() == "assignment")?;
    let kind = assignment.child_by_field_name("type")?;
    let left = assignment.child_by_field_name("left").filter(|l| l.kind() == "identifier")?;
    (!text_of(&kind, text).starts_with("ClassVar")).then(|| text_of(&left, text).to_owned())
}

/// The names `__init__` sets on `self`, anywhere in its body.
fn init(function: &Node, text: &str) -> Vec<String> {
    let named = function.child_by_field_name("name").is_some_and(|n| text_of(&n, text) == "__init__");
    let Some(body) = function.child_by_field_name("body").filter(|_| named) else { return Vec::new() };
    let mut out = Vec::new();
    let mut stack = vec![body];
    while let Some(n) = stack.pop() {
        if n.kind() == "assignment" {
            let left = n.child_by_field_name("left").filter(|l| l.kind() == "attribute");
            let on_self =
                left.and_then(|l| l.child_by_field_name("object")).is_some_and(|o| text_of(&o, text) == "self");
            if let Some(attribute) = left.and_then(|l| l.child_by_field_name("attribute")).filter(|_| on_self) {
                out.push((n.start_byte(), text_of(&attribute, text).to_owned()));
            }
        }
        // A function defined in `__init__` sets nothing on this `self`.
        if !matches!(n.kind(), "function_definition" | "lambda" | "class_definition") || n.id() == body.id() {
            let mut cursor = n.walk();
            stack.extend(n.named_children(&mut cursor));
        }
    }
    out.sort();
    out.into_iter().map(|(_, name)| name).collect()
}

/// `FIELDS = ("a", "b")` at the module's top level.
fn names(assignment: &Node, text: &str) -> Option<Record> {
    let at_top = assignment.parent().and_then(|s| s.parent()).is_some_and(|m| m.kind() == "module");
    let left = assignment.child_by_field_name("left").filter(|l| l.kind() == "identifier" && at_top)?;
    let name = text_of(&left, text);
    if !constant(name) {
        return None;
    }
    let mut right = assignment.child_by_field_name("right")?;
    // `frozenset({...})`, `tuple([...])`: the set or list they are built from.
    if right.kind() == "call" {
        let arguments = right.child_by_field_name("arguments").filter(|a| a.named_child_count() == 1)?;
        right = arguments.named_child(0)?;
    }
    if !matches!(right.kind(), "tuple" | "list" | "set") {
        return None;
    }
    let fields = names_in(&right, text)?;
    Some(Record { list: true, ..record(&left, text, fields, Vec::new()) })
}
