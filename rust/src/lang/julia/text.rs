//! The `text` capability for this pack (see ../text.rs).
use tree_sitter::Node;

use crate::lang::text::{Fault, Handler, Hatch, Level, Pair, Site, Text, inside, is_log, key_of, statements};

pub(in crate::lang) static CAP: Option<&Text> = Some(&Text {
    comments: "[(line_comment) (block_comment)] @comment",
    hatches: HATCHES,
    env_reads: Some(ENV_READS),
    env_defaults: Some(ENV_DEFAULTS),
    literal,
    assignment,
    comparison,
    handler: Some(handler),
    handler_calls: None,
    in_test: None,
});

static HATCHES: &[Hatch] = &[
    Hatch {
        kind: "test-skip",
        level: Level::Low,
        what: "a test is skipped",
        site: Site::Query(r#"((macro_identifier) @hatch (#eq? @hatch "@test_skip"))"#),
    },
    Hatch {
        kind: "test-broken",
        level: Level::Low,
        what: "a test is marked broken",
        site: Site::Query(r#"((macro_identifier) @hatch (#eq? @hatch "@test_broken"))"#),
    },
];

const ENV_READS: &str = r#"
(index_expression
  (identifier) @_e
  (vector_expression . (string_literal (content) @name) .)
  (#eq? @_e "ENV"))
(call_expression
  (identifier) @_f
  (argument_list . (identifier) @_e . (string_literal (content) @name))
  (#match? @_f "^(get|haskey)$") (#eq? @_e "ENV"))
"#;

const ENV_DEFAULTS: &str = r#"
(call_expression
  (identifier) @_f
  (argument_list . (identifier) @_e . (string_literal (content) @name) . (string_literal) @value .)
  (#eq? @_f "get") (#eq? @_e "ENV"))
"#;

fn literal(node: &Node, text: &str) -> Option<(usize, usize)> {
    if node.kind() != "string_literal" {
        return None;
    }
    let quotes = if text.get(node.byte_range()).is_some_and(|s| s.starts_with("\"\"\"")) { 3 } else { 1 };
    inside(node, quotes, quotes)
}

/// `token = "…"`, a keyword argument `f(; token = "…")`, a pair `"token" => "…"`.
fn assignment<'t>(node: &Node<'t>, text: &str) -> Option<Pair<'t>> {
    let parts = statements(node);
    let [target, op, value] = parts.as_slice() else { return None };
    let op = text.get(op.byte_range()).unwrap_or_default();
    let assigns = matches!(node.kind(), "assignment" | "named_argument") && op == "=";
    let pairs = node.kind() == "binary_expression" && op == "=>" && target.kind() == "string_literal";
    (assigns || pairs).then_some((*target, *value))
}

fn comparison<'t>(node: &Node<'t>, text: &str) -> Option<Pair<'t>> {
    let parts = statements(node);
    match (node.kind(), parts.as_slice()) {
        ("binary_expression", [left, op, right])
            if matches!(text.get(op.byte_range()), Some("==" | "!=" | "===" | "!==")) =>
        {
            Some((*left, *right))
        }
        _ => None,
    }
}

/// An empty `catch`, or one holding only `nothing`; one answering with a
/// default; one that only logs and rethrows. A name on the `catch` line with
/// no `;` before it is the exception's variable, not the body. Julia catches
/// every exception, so each of these hides every bug too.
fn handler(node: &Node, text: &str) -> Option<Handler> {
    if node.kind() != "catch_clause" {
        return None;
    }
    let row = node.start_position().row;
    let body = statements(node);
    let bound = body.first().filter(|first| {
        let between = text.get(node.start_byte()..first.start_byte()).unwrap_or_default();
        first.kind() == "identifier" && first.start_position().row == row && !between.contains(';')
    });
    let bound = bound.and_then(|b| text.get(b.byte_range()));
    let rest = body.get(usize::from(bound.is_some())..).unwrap_or_default();
    let nothing = |s: &Node| text.get(s.byte_range()) == Some("nothing");
    let (fault, level, message) = match rest {
        _ if rest.iter().all(nothing) => (Fault::Swallowed, Level::Medium, EMPTY),
        [only] if only.kind() == "return_statement" && only.named_child(0).is_none_or(|v| nothing(&v)) => {
            (Fault::Swallowed, Level::Medium, EMPTY)
        }
        [only] if is_default(&returned(only), text) => (Fault::Masked, Level::Medium, MASKED),
        [log, again] if logs(log, text) && rethrows(again, bound, text) => (Fault::LogRethrow, Level::Low, LOG_RETHROW),
        _ => return None,
    };
    Some(Handler {
        fault,
        level,
        message: message.to_owned(),
        key: key_of(text.get(node.byte_range()).unwrap_or_default()),
        row,
        why: (node.start_byte(), node.end_byte()),
    })
}

const EMPTY: &str = "an empty catch: the error is discarded without a trace";
const MASKED: &str = "a catch that answers the failure with a default: the caller cannot tell it from a real answer";
const LOG_RETHROW: &str = "the catch only logs and rethrows: let the error go on, and log it once where it is handled";

/// What `return v` returns, or the statement itself: a catch's last value is its result.
fn returned<'t>(stmt: &Node<'t>) -> Node<'t> {
    stmt.named_child(0).filter(|_| stmt.kind() == "return_statement").unwrap_or(*stmt)
}

/// `0`, `-1.5`, `"none"`, `[]`, `Dict()`. A string that interpolates carries
/// something of the error; a call with arguments may be a typed result; `false`
/// is a predicate's answer to "could it be done?".
fn is_default(value: &Node, text: &str) -> bool {
    match value.kind() {
        "integer_literal" | "float_literal" | "character_literal" => true,
        "string_literal" => !statements(value).iter().any(|c| c.kind() == "string_interpolation"),
        "vector_expression" => value.named_child_count() == 0,
        "unary_expression" => {
            value.named_child(1).is_some_and(|v| matches!(v.kind(), "integer_literal" | "float_literal"))
        }
        "call_expression" => {
            let name = value.named_child(0).and_then(|f| text.get(f.byte_range()));
            let empty = value.named_child(1).is_some_and(|a| a.named_child_count() == 0);
            empty && matches!(name, Some("Dict" | "Set" | "Vector" | "String"))
        }
        _ => false,
    }
}

/// `@warn …`, `@error …`, `@info …`, `@debug …`, `@logmsg …`, `println(…)`.
fn logs(stmt: &Node, text: &str) -> bool {
    let name = stmt.named_child(0).and_then(|n| text.get(n.byte_range())).unwrap_or_default();
    match stmt.kind() {
        "macrocall_expression" => matches!(name, "@warn" | "@error" | "@info" | "@debug" | "@logmsg"),
        "call_expression" => is_log(name),
        _ => false,
    }
}

/// `rethrow()`, `rethrow(e)`, `throw(e)` of the caught name. `throw(Wrapped(…,
/// e))` says what failed at this layer: context, not a rethrow.
fn rethrows(stmt: &Node, bound: Option<&str>, text: &str) -> bool {
    let name = stmt.named_child(0).and_then(|n| text.get(n.byte_range()));
    let args = stmt.named_child(1).map(|a| statements(&a)).unwrap_or_default();
    let of_bound = |a: &Node| a.kind() == "identifier" && text.get(a.byte_range()) == bound && bound.is_some();
    stmt.kind() == "call_expression"
        && match (name, args.as_slice()) {
            (Some("rethrow"), []) => true,
            (Some("rethrow" | "throw"), [e]) => of_bound(e),
            _ => false,
        }
}
