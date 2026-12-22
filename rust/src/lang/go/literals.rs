//! The `literals` capability for Go (see ../literals.rs): strings, and
//! composite literals built only of literals — a slice or array is a list, a
//! map or a struct (`Refusal{Code: 400, Errors: []string{}}`) a map keyed by
//! its keys or field names. Left out: imports, struct tags, a map key or an
//! index, what `fmt`'s printers, `log`, `slog` and `panic` print, and a format
//! with a verb (`fmt.Errorf("no user %d", id)`); a plain `fmt.Errorf` message
//! is a value, as `errors.New`'s is. Go's tests are files of their own, which
//! the check does not read.
use tree_sitter::{Node, Tree};

use crate::lang::literals::{Found, Literals, Seen, Value, all, call_of, items, walk};
use crate::lang::text::{inside, is_log};
use crate::lang::text_of;

pub(in crate::lang) static CAP: Option<&Literals> = Some(&Literals { found });

pub(super) const STRINGS: &[&str] = &["interpreted_string_literal", "raw_string_literal"];

fn found(tree: &Tree, text: &str) -> Vec<Found> {
    walk(tree, text, judge)
}

fn judge(node: Node, text: &str) -> Seen {
    match node.kind() {
        kind if STRINGS.contains(&kind) && (key(&node) || formatted(&node, text)) => Seen::Skip,
        kind if STRINGS.contains(&kind) => contents(&node, text).map_or(Seen::Skip, |s| Seen::Literal(Value::Text(s))),
        "composite_literal" => value(node, text).map_or(Seen::Enter, Seen::Literal),
        // A field's strings are its tag: an encoder's instructions.
        "import_declaration" | "field_declaration" => Seen::Skip,
        "call_expression" if prints(&node, text) => Seen::Skip,
        _ => Seen::Enter,
    }
}

/// A map literal's key (`{"a": f}`), or an index (`m["a"]`).
fn key(node: &Node) -> bool {
    let Some(holder) = node.parent() else { return false };
    let element = holder.kind() == "literal_element";
    let keyed = holder.parent().filter(|k| element && k.kind() == "keyed_element");
    let indexed =
        holder.kind() == "index_expression" && holder.child_by_field_name("index").is_some_and(|i| i.id() == node.id());
    indexed || keyed.and_then(|k| k.child_by_field_name("key")).is_some_and(|k| k.id() == holder.id())
}

/// The callee as written: `fmt.Printf`, `panic`.
fn callee<'t>(call: &Node, text: &'t str) -> &'t str {
    call.child_by_field_name("function").map_or("", |f| text_of(&f, text))
}

/// A call whose strings are output: `fmt.Println`, `log.Printf`,
/// `slog.Info`, `logger.Warn`, `panic`.
fn prints(call: &Node, text: &str) -> bool {
    let name = callee(call, text);
    let (package, function) = name.split_once('.').unwrap_or(("", name));
    let printer = package == "fmt" && function != "Errorf";
    printer || matches!(package, "log" | "slog") || matches!(name, "panic" | "print" | "println") || is_log(name)
}

/// The format of `fmt.Errorf` when it has a verb: the message is built.
fn formatted(node: &Node, text: &str) -> bool {
    let errorf = call_of(node, "argument_list").is_some_and(|c| callee(&c, text) == "fmt.Errorf");
    errorf && contents(node, text).is_some_and(|s| s.replace("%%", "").contains('%'))
}

/// Between the quotes or the backquotes, escapes as written.
pub(super) fn contents(node: &Node, text: &str) -> Option<String> {
    let (from, to) = inside(node, 1, 1)?;
    text.get(from..to).map(str::to_owned)
}

fn value(node: Node, text: &str) -> Option<Value> {
    match node.kind() {
        kind if STRINGS.contains(&kind) => contents(&node, text).map(Value::Text),
        "int_literal" | "float_literal" | "imaginary_literal" | "rune_literal" | "true" | "false" | "nil" => {
            Some(Value::Atom(text_of(&node, text).to_owned()))
        }
        "unary_expression" => {
            let number = node.child_by_field_name("operand").is_some_and(|o| o.kind().ends_with("_literal"));
            number.then(|| Value::Atom(text_of(&node, text).to_owned()))
        }
        "composite_literal" => value(node.child_by_field_name("body")?, text),
        "literal_value" => elements(node, text),
        "literal_element" | "parenthesized_expression" => items(&node).first().and_then(|n| value(*n, text)),
        _ => None,
    }
}

/// A list when no element is keyed, a map when every one is.
fn elements(body: Node, text: &str) -> Option<Value> {
    let found = items(&body);
    if found.iter().all(|e| e.kind() == "literal_element") {
        return all(&body, text, value).map(Value::List);
    }
    let mut entries = Vec::with_capacity(found.len());
    for pair in found {
        let k = pair.child_by_field_name("key").filter(|_| pair.kind() == "keyed_element")?;
        entries
            .push((key_name(&items(&k).into_iter().next()?, text)?, value(pair.child_by_field_name("value")?, text)?));
    }
    Some(Value::Map(entries))
}

/// A key as the map names it: a field, a string or a number.
fn key_name(k: &Node, text: &str) -> Option<String> {
    match k.kind() {
        kind if STRINGS.contains(&kind) => contents(k, text),
        "field_identifier" | "identifier" | "int_literal" => Some(text_of(k, text).to_owned()),
        _ => None,
    }
}
