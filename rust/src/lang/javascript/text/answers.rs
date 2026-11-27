//! Whether a `catch` that returns a default is giving one of its function's own
//! answers (#136). JavaScript cannot name the failure it catches, so a `catch`
//! is not broad by choice; what tells a decision from masking is whether the
//! caller was already made to handle the value:
//!
//! - the function returns the same literal on another path (`if (!raw) return
//!   null`, `… ? u.host : ""`), or declares it (`: string | null`);
//! - the literal is one of the function's string answers (`return "only http
//!   and https"` beside `catch { return "not a URL" }`);
//! - the `try` holds one statement, and a comment gives the reason (on the
//!   handler, the `try`, or the function), or that statement parses or reads
//!   an optional source: `JSON.parse`, `new URL`, `decodeURIComponent`, a file
//!   or storage read. "Not one" is what such a helper answers; a process run or
//!   a request (`fetch`, `execFileSync`) can fail for reasons the caller needs.
//!
//! `async function users() { try { return await db.all(); } catch { return []; } }`
//! is none of these: only the failure answers `[]`.
use tree_sitter::Node;

use super::super::functions::KINDS;
use crate::lang::text::statements;

/// Whether `value`, returned by the handler `clause`, is an answer its function gives anyway.
pub(super) fn answers(clause: &Node, value: &Node, text: &str) -> bool {
    let Some(function) = enclosing(clause) else { return false };
    let mut tails = Vec::new();
    if let Some(body) = function.child_by_field_name("body") {
        if body.kind() == "statement_block" {
            returns(&body, clause, &mut tails);
        } else {
            tail(body, &mut tails);
        }
    }
    let same = source(value, text);
    tails.iter().any(|t| source(t, text) == same)
        || (matches!(value.kind(), "null" | "undefined") && declares(&function, value.kind()))
        || (non_empty_string(value, text) && tails.iter().any(|t| non_empty_string(t, text)))
        || narrow(clause).is_some_and(|only| reasoned(clause, &function) || reads(&only, text))
}

/// The standard library's parses and reads, by the callee's last segment.
const READS: &[&str] = &[
    "parse",
    "decodeURIComponent",
    "decodeURI",
    "atob",
    "BigInt",
    "json",
    "URL",
    "URLSearchParams",
    "readFileSync",
    "readFile",
    "readdirSync",
    "readdir",
    "statSync",
    "lstatSync",
    "getItem",
];

/// `statement` calls a parse or read (`JSON.parse`, not any `parse`), or touches browser storage.
fn reads(node: &Node, text: &str) -> bool {
    let callee = match node.kind() {
        "call_expression" => node.child_by_field_name("function"),
        "new_expression" => node.child_by_field_name("constructor"),
        _ => None,
    };
    let callee = callee.and_then(|c| text.get(c.byte_range())).unwrap_or_default();
    let last = callee.rsplit('.').next().unwrap_or_default();
    let read = READS.contains(&last) && (last != "parse" || callee == "JSON.parse");
    let storage = matches!(node.kind(), "identifier" | "property_identifier")
        && matches!(text.get(node.byte_range()), Some("localStorage" | "sessionStorage"));
    let mut cursor = node.walk();
    let below = node.named_children(&mut cursor).any(|c| !KINDS.contains(&c.kind()) && reads(&c, text));
    read || storage || below
}

fn enclosing<'t>(node: &Node<'t>) -> Option<Node<'t>> {
    let mut at = node.parent();
    while let Some(n) = at {
        if KINDS.contains(&n.kind()) {
            return Some(n);
        }
        at = n.parent();
    }
    None
}

/// The values `return` statements under `node` give, outside `skip` and nested functions.
fn returns<'t>(node: &Node<'t>, skip: &Node, out: &mut Vec<Node<'t>>) {
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        if child.id() == skip.id() || KINDS.contains(&child.kind()) {
            continue;
        }
        if child.kind() == "return_statement" {
            if let Some(v) = child.named_child(0) {
                tail(v, out);
            }
            continue;
        }
        returns(&child, skip, out);
    }
}

/// What an expression can evaluate to as written: either branch of `?:`, the
/// fallback of `??` and `||`, through parentheses and `as`.
fn tail<'t>(value: Node<'t>, out: &mut Vec<Node<'t>>) {
    if let Some(inner) = unwrapped(&value) {
        return tail(inner, out);
    }
    out.push(value);
    for branch in branches(&value) {
        tail(branch, out);
    }
}

fn unwrapped<'t>(value: &Node<'t>) -> Option<Node<'t>> {
    let wraps = matches!(value.kind(), "parenthesized_expression" | "as_expression" | "satisfies_expression");
    wraps.then(|| value.named_child(0)).flatten()
}

fn branches<'t>(value: &Node<'t>) -> Vec<Node<'t>> {
    let fields: &[&str] = match value.kind() {
        "ternary_expression" => &["consequence", "alternative"],
        "binary_expression" => {
            let op = value.child_by_field_name("operator").map(|o| o.kind());
            if matches!(op, Some("??" | "||")) { &["right"] } else { &[] }
        }
        _ => &[],
    };
    fields.iter().filter_map(|f| value.child_by_field_name(f)).collect()
}

/// The function's declared return type names `null` (or `undefined`): `Promise<T | null>`.
fn declares(function: &Node, kind: &str) -> bool {
    let Some(declared) = function.child_by_field_name("return_type") else { return false };
    names(&declared, kind)
}

fn names(node: &Node, kind: &str) -> bool {
    let mut cursor = node.walk();
    node.kind() == kind || node.children(&mut cursor).any(|c| names(&c, kind))
}

fn non_empty_string(value: &Node, text: &str) -> bool {
    value.kind() == "string" && source(value, text).len() > 2
}

/// The one statement of the `try` the handler belongs to, when it holds one.
fn narrow<'t>(clause: &Node<'t>) -> Option<Node<'t>> {
    let block = clause.parent().filter(|t| t.kind() == "try_statement")?.child_by_field_name("body")?;
    match statements(&block).as_slice() {
        [only] => Some(*only),
        _ => None,
    }
}

/// A comment in the handler, or on the lines just above the `try` or the function.
fn reasoned(clause: &Node, function: &Node) -> bool {
    let inside = clause.child_by_field_name("body").is_some_and(|b| {
        let mut cursor = b.walk();
        b.named_children(&mut cursor).any(|c| c.kind() == "comment")
    });
    let try_statement = clause.parent();
    inside || try_statement.is_some_and(|t| above(&t)) || above(&statement_of(function))
}

/// The statement a function is written in: `export const f = () => …` for the arrow.
fn statement_of<'t>(function: &Node<'t>) -> Node<'t> {
    let mut at = *function;
    while let Some(p) = at.parent() {
        if matches!(p.kind(), "program" | "statement_block" | "class_body") {
            break;
        }
        at = p;
    }
    at
}

/// A comment ends on the line before `node` starts.
fn above(node: &Node) -> bool {
    node.prev_sibling()
        .is_some_and(|c| c.kind() == "comment" && c.end_position().row.saturating_add(1) == node.start_position().row)
}

fn source(node: &Node, text: &str) -> String {
    text.get(node.byte_range()).unwrap_or_default().split_whitespace().collect()
}
