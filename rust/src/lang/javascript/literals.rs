//! The `literals` capability for JavaScript and TypeScript (see ../literals.rs).
use tree_sitter::{Node, Tree};

use crate::lang::literals::{Found, Literals, Seen, Value, all, call_of, holder, items, walk};
use crate::lang::text::{inside, is_log};
use crate::lang::text_of;

pub(in crate::lang) static CAP: Option<&Literals> = Some(&Literals { found });

fn found(tree: &Tree, text: &str) -> Vec<Found> {
    walk(tree, text, judge)
}

fn judge(node: Node, text: &str) -> Seen {
    match node.kind() {
        "string" | "template_string" if directive(&node) || key(&node) || formatted(&node, text) => Seen::Skip,
        "string" | "template_string" => contents(node, text).map_or(Seen::Skip, |s| Seen::Literal(Value::Text(s))),
        "object" => map(node, text).map_or(Seen::Enter, Seen::Literal),
        // An import's source is a path; a type's strings are types; a JSX
        // attribute's string is markup (a class list, a label).
        "import_statement" | "jsx_attribute" => Seen::Skip,
        kind if kind.ends_with("type") || kind.starts_with("type_") || kind == "interface_declaration" => Seen::Skip,
        "call_expression" if loads_or_reports(&node, text) => Seen::Skip,
        _ => Seen::Enter,
    }
}

/// `"use strict"`, `"use client"`: a string standing alone as a statement.
fn directive(node: &Node) -> bool {
    node.parent().is_some_and(|p| p.kind() == "expression_statement" && p.named_child_count() == 1)
}

/// An object's key, a member's name, or a re-export's source.
fn key(node: &Node) -> bool {
    holder(node).is_some_and(|h| match h.kind() {
        "pair" => h.child_by_field_name("key").is_some_and(|k| k.id() == node.id()),
        "subscript_expression" => h.child_by_field_name("index").is_some_and(|i| i.id() == node.id()),
        "export_statement" => true,
        _ => false,
    })
}

/// A log call's message.
fn formatted(node: &Node, text: &str) -> bool {
    call_of(node, "arguments").is_some_and(|c| loads_or_reports(&c, text))
}

/// `require(…)`, `import(…)`, `console.log(…)`, `logger.warn(…)`.
fn loads_or_reports(call: &Node, text: &str) -> bool {
    let callee = call.child_by_field_name("function").map_or("", |f| text_of(&f, text));
    matches!(callee, "require" | "import" | "require.resolve") || is_log(callee)
}

/// A string's contents; none for a template that interpolates.
fn contents(node: Node, text: &str) -> Option<String> {
    if items(&node).iter().any(|c| c.kind() == "template_substitution") {
        return None;
    }
    let (from, to) = inside(&node, 1, 1)?;
    text.get(from..to).map(str::to_owned)
}

fn value(node: Node, text: &str) -> Option<Value> {
    match node.kind() {
        "string" | "template_string" => contents(node, text).map(Value::Text),
        "number" | "true" | "false" | "null" => Some(Value::Atom(text_of(&node, text).to_owned())),
        "undefined" => Some(Value::Atom("undefined".to_owned())),
        "unary_expression" => {
            let number = node.child_by_field_name("argument").is_some_and(|a| a.kind() == "number");
            number.then(|| Value::Atom(text_of(&node, text).to_owned()))
        }
        "array" => all(&node, text, value).map(Value::List),
        "object" => map(node, text),
        "parenthesized_expression" | "as_expression" | "satisfies_expression" => {
            items(&node).first().and_then(|n| value(*n, text))
        }
        _ => None,
    }
}

/// An object whose keys are names, strings or numbers and whose values are literals.
fn map(node: Node, text: &str) -> Option<Value> {
    let mut entries = Vec::new();
    for pair in items(&node) {
        let k = pair.child_by_field_name("key").filter(|_| pair.kind() == "pair")?;
        let name = match k.kind() {
            "string" => contents(k, text)?,
            "property_identifier" | "number" => text_of(&k, text).to_owned(),
            _ => return None,
        };
        entries.push((name, value(pair.child_by_field_name("value")?, text)?));
    }
    Some(Value::Map(entries))
}
