//! What a Rust handler does with the error besides dropping it: answer it with
//! a success (`Err(_) => Ok(Vec::new())`), or log it and hand it on unchanged
//! (`Err(e) => { error!(…); return Err(e) }`, `.map_err(|e| { warn!(…); e })`).
use tree_sitter::Node;

use super::is_err;
use crate::lang::text::{LOG_LEVELS, is_log, statements};
use crate::lang::text_of;

/// `Err(_) => Ok(<default>)`, or `return Ok(<default>)`, alone or in a block:
/// the caller reads the failure as success. `Ok(None)` and `Err(e) => Err(…)`
/// are typed answers the caller can tell apart; an arm with a guard or a
/// pattern inside the `Err` (`Err(e) if denied(&e)`, `Err(NotFound)`) is the
/// narrow handler answering the failure it names. Neither is counted.
pub(super) fn masks(arm: &Node, text: &str) -> bool {
    let pattern = arm.child_by_field_name("pattern");
    let guarded = pattern.is_some_and(|p| p.child_by_field_name("condition").is_some());
    let err = pattern.and_then(|p| p.named_child(0)).filter(|p| is_err(p, text));
    // `Err(NotFound)` parses as a binding; a capital says it is a variant.
    let any = err.is_some_and(|p| {
        p.named_child(1).is_none_or(|b| b.kind() == "identifier" && !text_of(&b, text).starts_with(char::is_uppercase))
    });
    let value = arm.child_by_field_name("value").and_then(|v| sole(&v));
    let ok = value.and_then(|v| unreturned(&v)).filter(|c| c.kind() == "call_expression" && callee(c, text) == "Ok");
    let answer = ok.and_then(|c| c.child_by_field_name("arguments")).map(|a| statements(&a));
    any && !guarded && matches!(answer.as_deref(), Some([v]) if is_default(v, text))
}

/// `Err(e) => { log!(…); return Err(e) }` or `{ log!(…); Err(e) }`.
pub(super) fn logs_and_rethrows_arm(arm: &Node, text: &str) -> bool {
    let pattern = arm.child_by_field_name("pattern").and_then(|p| p.named_child(0)).filter(|p| is_err(p, text));
    let bound = pattern.and_then(|p| p.named_child(1)).filter(|b| b.kind() == "identifier").map(|b| text_of(&b, text));
    let body = arm.child_by_field_name("value").filter(|v| v.kind() == "block").map(|b| statements(&b));
    let Some([log, again]) = body.as_deref() else { return false };
    let again = unreturned(&unwrap_statement(again));
    let rethrown = again.filter(|c| c.kind() == "call_expression" && callee(c, text) == "Err").is_some_and(|c| {
        let args = c.child_by_field_name("arguments").map(|a| statements(&a)).unwrap_or_default();
        matches!(args.as_slice(), [e] if e.kind() == "identifier" && Some(text_of(e, text)) == bound)
    });
    logs(log, text) && rethrown
}

/// `.map_err(|e| { log!(…); e })`: the closure logs and gives the error back.
pub(super) fn logs_and_rethrows_map(call: &Node, text: &str) -> bool {
    let field = call.child_by_field_name("function").and_then(|f| f.child_by_field_name("field"));
    let closure = call
        .child_by_field_name("arguments")
        .and_then(|a| a.named_child(0))
        .filter(|c| c.kind() == "closure_expression");
    let param = closure.and_then(|c| c.child_by_field_name("parameters")).and_then(|p| p.named_child(0));
    let param = param.filter(|p| p.kind() == "identifier").map(|p| text_of(&p, text));
    let body =
        closure.and_then(|c| c.child_by_field_name("body")).filter(|b| b.kind() == "block").map(|b| statements(&b));
    let gives_back = match body.as_deref() {
        Some([log, e]) => logs(log, text) && e.kind() == "identifier" && Some(text_of(e, text)) == param,
        _ => false,
    };
    field.is_some_and(|f| text_of(&f, text) == "map_err") && gives_back
}

/// `error!(…);`, `log::warn!(…);`, `tracing::info!(…);`, `eprintln!(…);`.
fn logs(stmt: &Node, text: &str) -> bool {
    let mac = unwrap_statement(stmt);
    let name = mac.child_by_field_name("macro").filter(|_| mac.kind() == "macro_invocation").map(|m| text_of(&m, text));
    name.is_some_and(|n| is_log(n) || LOG_LEVELS.contains(&n))
}

/// An arm's value, or a block's one statement.
fn sole<'t>(value: &Node<'t>) -> Option<Node<'t>> {
    if value.kind() != "block" {
        return Some(*value);
    }
    match statements(value).as_slice() {
        [only] => Some(unwrap_statement(only)),
        _ => None,
    }
}

fn unwrap_statement<'t>(stmt: &Node<'t>) -> Node<'t> {
    stmt.named_child(0).filter(|_| stmt.kind() == "expression_statement").unwrap_or(*stmt)
}

/// `return v` as `v`; anything else as itself.
fn unreturned<'t>(value: &Node<'t>) -> Option<Node<'t>> {
    if value.kind() == "return_expression" { value.named_child(0) } else { Some(*value) }
}

fn callee<'s>(call: &Node, text: &'s str) -> &'s str {
    call.child_by_field_name("function").map_or("", |f| text_of(&f, text))
}

/// `()`, a literal, `Vec::new()`, `T::default()`, `Default::default()`, `vec![]`.
/// Not a `bool`: `Ok(false)` is a predicate's answer to "could it be done?".
fn is_default(value: &Node, text: &str) -> bool {
    match value.kind() {
        "unit_expression" | "integer_literal" | "float_literal" | "string_literal" | "char_literal" => true,
        "call_expression" => {
            let empty = value.child_by_field_name("arguments").is_some_and(|a| a.named_child_count() == 0);
            let name = callee(value, text);
            empty && (name.ends_with("::new") || name.ends_with("::default"))
        }
        "macro_invocation" => {
            let name = value.child_by_field_name("macro").map_or("", |m| text_of(&m, text));
            name == "vec" && value.named_child(1).is_some_and(|t| t.named_child_count() == 0)
        }
        _ => false,
    }
}
