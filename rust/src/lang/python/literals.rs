//! The `literals` capability for Python (see ../literals.rs).
use tree_sitter::{Node, Tree};

use crate::lang::literals::{Found, Literals, Seen, Value, all, call_of, holder, items, walk};
use crate::lang::text::is_log;
use crate::lang::text_of;

pub(in crate::lang) static CAP: Option<&Literals> = Some(&Literals { found });

fn found(tree: &Tree, text: &str) -> Vec<Found> {
    walk(tree, text, judge)
}

fn judge(node: Node, text: &str) -> Seen {
    match node.kind() {
        "string" | "concatenated_string" if prose(&node) || key(&node) || formatted(&node, text) => Seen::Skip,
        "string" | "concatenated_string" => contents(node, text).map_or(Seen::Skip, |s| Seen::Literal(Value::Text(s))),
        "dictionary" => map(node, text).map_or(Seen::Enter, Seen::Literal),
        // An annotation's strings are forward references; an import names a module.
        "type" | "import_statement" | "import_from_statement" | "future_import_statement" => Seen::Skip,
        "call" if reports(&node, text) => Seen::Skip,
        _ => Seen::Enter,
    }
}

/// A string standing alone as a statement: a docstring, or prose where one
/// would be (after an attribute).
fn prose(node: &Node) -> bool {
    node.parent().is_some_and(|p| p.kind() == "expression_statement" && p.named_child_count() == 1)
}

/// A dictionary's key, or a keyword's: a name, not a value.
fn key(node: &Node) -> bool {
    holder(node).is_some_and(|h| {
        h.kind() == "pair" && h.child_by_field_name("key").is_some_and(|k| k.id() == node.id())
            || h.kind() == "subscript" && h.child_by_field_name("value").is_none_or(|v| v.id() != node.id())
    })
}

/// A format: `"… %s" % x`, `"… {}".format(x)`, or the message of a log call.
fn formatted(node: &Node, text: &str) -> bool {
    let Some(h) = holder(node) else { return false };
    let operand = h.kind() == "binary_operator"
        && h.child_by_field_name("operator").is_some_and(|o| text_of(&o, text) == "%")
        && h.child_by_field_name("left").is_some_and(|l| l.id() == node.id());
    let receiver = h.kind() == "attribute"
        && h.child_by_field_name("attribute").is_some_and(|a| matches!(text_of(&a, text), "format" | "format_map"));
    operand || receiver || call_of(node, "argument_list").is_some_and(|c| reports(&c, text))
}

/// A call that only reports (`logger.info`, `print`) or warns.
fn reports(call: &Node, text: &str) -> bool {
    let callee = call.child_by_field_name("function").map_or("", |f| text_of(&f, text));
    is_log(callee) || callee == "warnings.warn" || callee == "warn"
}

/// A string's contents, its parts joined; none when it interpolates.
fn contents(node: Node, text: &str) -> Option<String> {
    let parts = if node.kind() == "concatenated_string" { items(&node) } else { vec![node] };
    let mut out = String::new();
    for part in parts {
        let inner = items(&part);
        if inner.iter().any(|c| c.kind() == "interpolation") {
            return None;
        }
        let start = inner.first().filter(|c| c.kind() == "string_start")?;
        let end = inner.last().filter(|c| c.kind() == "string_end")?;
        out.push_str(text.get(start.end_byte()..end.start_byte())?);
    }
    Some(out)
}

fn value(node: Node, text: &str) -> Option<Value> {
    match node.kind() {
        "string" | "concatenated_string" => contents(node, text).map(Value::Text),
        "integer" | "float" | "true" | "false" | "none" => Some(Value::Atom(text_of(&node, text).to_owned())),
        "unary_operator" => {
            let number = node.child_by_field_name("argument").is_some_and(|a| matches!(a.kind(), "integer" | "float"));
            number.then(|| Value::Atom(text_of(&node, text).to_owned()))
        }
        "list" | "tuple" => all(&node, text, value).map(Value::List),
        "dictionary" => map(node, text),
        _ => None,
    }
}

/// A dictionary whose keys are strings or numbers and whose values are literals.
fn map(node: Node, text: &str) -> Option<Value> {
    let mut entries = Vec::new();
    for pair in items(&node) {
        let k = pair.child_by_field_name("key").filter(|_| pair.kind() == "pair")?;
        let name = match k.kind() {
            "string" => contents(k, text)?,
            "integer" | "float" => text_of(&k, text).to_owned(),
            _ => return None,
        };
        entries.push((name, value(pair.child_by_field_name("value")?, text)?));
    }
    Some(Value::Map(entries))
}
