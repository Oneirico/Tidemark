//! Go's error handlers (see ../../text.rs, `Text::handler`). Go has no
//! `catch`: an error is a value, handled by the `if err != nil` after the
//! call, and a panic is caught by `recover()`. What drops an error:
//!
//! - an `if err != nil {}` with nothing in it and no `else`;
//! - `_ = f()`: every result of a call bound to nothing. `fmt.Fprint…` is
//!   not counted, as Rust's `let _ = write!(…)` is not: into a buffer it
//!   cannot fail, and its error is the writer's to report;
//! - `recover()` as a statement, its value dropped: every panic caught, and
//!   nothing done with it — the broad catch, as Rust's `catch_unwind` is;
//! - an `if err != nil` whose only statements are a log line and a `return`
//!   of `err` itself: logged here, and again at every layer it passes.
//!
//! `if err != nil { return nil }` may be a masked failure or a lookup's
//! "not found"; without the function's contract it cannot be told, so it is
//! not counted.
use tree_sitter::Node;

use crate::lang::text::{Fault, Handler, Level, is_log, key_of, statements};
use crate::lang::text_of;

/// A node kind, what makes one of them a handler, what it does wrong.
type Rule = (&'static str, fn(&Node, &str) -> bool, Fault, &'static str);

static RULES: &[Rule] = &[
    ("if_statement", empty_if_err, Fault::Swallowed, "an empty `if err != nil {}`: the error is checked and dropped"),
    (
        "assignment_statement",
        discards,
        Fault::Swallowed,
        "`_ =` discards what the call returns: an error in it goes without a trace",
    ),
    (
        "expression_statement",
        drops_recover,
        Fault::Broad,
        "`recover()` with its value dropped catches every panic and does nothing with it; a panic is a bug",
    ),
    (
        "if_statement",
        logs_and_returns,
        Fault::LogRethrow,
        "the handler only logs and returns the error: let it go on, and log it once where it is handled",
    ),
];

pub(super) fn handler(node: &Node, text: &str) -> Option<Handler> {
    let &(_, _, fault, message) = RULES.iter().find(|(kind, holds, ..)| node.kind() == *kind && holds(node, text))?;
    // An `if` is keyed by its header: the body is what changes, not what is checked.
    let header = match node.kind() {
        "if_statement" => node.start_byte()..node.child_by_field_name("consequence")?.start_byte(),
        _ => node.byte_range(),
    };
    Some(Handler {
        fault,
        level: if fault == Fault::LogRethrow { Level::Low } else { Level::Medium },
        message: message.to_owned(),
        key: key_of(text.get(header).unwrap_or_default()),
        row: node.start_position().row,
        // A comment in the empty block, or after the statement, says why.
        why: (node.start_byte(), end_of_line(node, text)),
    })
}

/// The end of the line `node` ends on: a trailing `// why` is on it.
fn end_of_line(node: &Node, text: &str) -> usize {
    let rest = text.get(node.end_byte()..).unwrap_or_default();
    node.end_byte().saturating_add(rest.find('\n').unwrap_or(rest.len()))
}

/// `err != nil`, `nil != err`, for a name that is an error by Go's naming
/// (`err`, `closeErr`, `errClose`).
fn checks_err<'t>(node: &Node<'t>, text: &str) -> Option<Node<'t>> {
    let condition = node.child_by_field_name("condition").filter(|c| c.kind() == "binary_expression")?;
    let op = condition.child_by_field_name("operator")?;
    let (left, right) = (condition.child_by_field_name("left")?, condition.child_by_field_name("right")?);
    let name = match (text_of(&left, text), text_of(&right, text)) {
        (_, "nil") => left,
        ("nil", _) => right,
        _ => return None,
    };
    let named = text_of(&name, text);
    let is_err = named == "err" || named.ends_with("Err") || (named.starts_with("err") && named.len() > 3);
    (op.kind() == "!=" && name.kind() == "identifier" && is_err).then_some(name)
}

fn empty_if_err(node: &Node, text: &str) -> bool {
    let empty = node.child_by_field_name("consequence").is_some_and(|b| body(&b).is_empty());
    empty && node.child_by_field_name("alternative").is_none() && checks_err(node, text).is_some()
}

/// A block's statements: the grammar wraps them in a `statement_list`.
fn body<'t>(block: &Node<'t>) -> Vec<Node<'t>> {
    statements(block)
        .into_iter()
        .flat_map(|s| if s.kind() == "statement_list" { statements(&s) } else { vec![s] })
        .collect()
}

/// `_ = f()`, `_, _ = f()`: a call whose every result is dropped.
fn discards(node: &Node, text: &str) -> bool {
    let (Some(left), Some(right)) = (node.child_by_field_name("left"), node.child_by_field_name("right")) else {
        return false;
    };
    let blank = statements(&left).iter().all(|n| text_of(n, text) == "_");
    let assigns = node.child_by_field_name("operator").is_some_and(|o| o.kind() == "=");
    let calls = statements(&right);
    let call = calls.first().filter(|c| calls.len() == 1 && c.kind() == "call_expression");
    let callee = call.and_then(|c| c.child_by_field_name("function")).map_or("", |f| text_of(&f, text));
    blank && assigns && call.is_some() && !callee.starts_with("fmt.Fprint")
}

/// A log call: one the other packs know, or the standard library's `log`
/// and `slog` packages, whose `Print…` and `…Context` the shared list lacks.
fn logs(callee: &str) -> bool {
    let std = callee.split_once('.').is_some_and(|(pkg, f)| {
        let f = f.strip_suffix("Context").unwrap_or(f);
        matches!(pkg, "log" | "slog")
            && matches!(f, "Print" | "Printf" | "Println" | "Debug" | "Info" | "Warn" | "Error")
    });
    std || is_log(callee)
}

/// `recover()` as a statement.
fn drops_recover(node: &Node, text: &str) -> bool {
    let call = node.named_child(0).filter(|c| c.kind() == "call_expression");
    call.and_then(|c| c.child_by_field_name("function")).is_some_and(|f| text_of(&f, text) == "recover")
}

/// `if err != nil { log.Printf(…, err); return err }`, the error returned
/// last (`return nil, err`). `return fmt.Errorf("load: %w", err)` says what
/// failed at this layer: context, not a rethrow.
fn logs_and_returns(node: &Node, text: &str) -> bool {
    let Some(err) = checks_err(node, text) else { return false };
    let Some(block) = node.child_by_field_name("consequence") else { return false };
    let [log, ret] = body(&block)[..] else { return false };
    let call = log.named_child(0).filter(|c| log.kind() == "expression_statement" && c.kind() == "call_expression");
    let logs = call.and_then(|c| c.child_by_field_name("function")).is_some_and(|f| logs(text_of(&f, text)));
    let values = ret.named_child(0).filter(|_| ret.kind() == "return_statement").map(|l| statements(&l));
    let last = values.as_ref().and_then(|v| v.last()).map(|v| text_of(v, text));
    logs && last == Some(text_of(&err, text))
}
