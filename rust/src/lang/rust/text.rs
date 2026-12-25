//! The `text` capability for this pack (see ../text.rs). Rust writes its
//! hatches as attributes and keywords, never as comment directives, so every
//! one is matched as a node: `#[allow]` in a doc comment or a string is prose.
//!
//! Rust keeps its unit tests in the file they test, under `#[cfg(test)]`, so
//! the checks' test-file exemption (`error-handling`, and `config-in-code`'s
//! credential and environment-name rules) is reached here: a handler, an
//! assignment or a comparison inside test code is not one.
use tree_sitter::Node;

use crate::lang::text::{Fault, Handler, Hatch, Level, Pair, Site, Text, inside, key_of, statements};
use crate::lang::text_of;

/// The attribute `$lint(…)` on `$item`, written alone or inside `cfg_attr(…)`.
macro_rules! lint_attr {
    ($item:literal, $lint:literal) => {
        concat!(
            "(",
            $item,
            r#" (attribute . (identifier) @_a (#eq? @_a ""#,
            $lint,
            r#""))) @hatch
("#,
            $item,
            r#" (attribute . (identifier) @_c arguments: (token_tree (identifier) @_a . (token_tree))
  (#eq? @_c "cfg_attr") (#eq? @_a ""#,
            $lint,
            r#""))) @hatch
"#
        )
    };
}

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
    in_test: Some(in_test),
});

// An inner `#![allow]` covers the whole module it opens (the crate, at
// `lib.rs`): medium, as a file-wide `eslint-disable` is. An outer one covers
// the item under it: low. `#[expect]` is low wherever it is written: the
// compiler warns once the lint stops firing, so it cannot outlive its reason.
// Inside `cfg_attr(…)` it is the same suppression, switched on by a condition.
static HATCHES: &[Hatch] = &[
    Hatch {
        kind: "lint-allow-module",
        level: Level::Medium,
        what: "`#![allow(…)]` silences a lint for the whole module",
        site: Site::Query(lint_attr!("inner_attribute_item", "allow")),
    },
    Hatch {
        kind: "lint-allow",
        level: Level::Low,
        what: "`#[allow(…)]` suppresses a lint",
        site: Site::Query(lint_attr!("attribute_item", "allow")),
    },
    Hatch {
        kind: "lint-expect",
        level: Level::Low,
        what: "`#[expect(…)]` suppresses a lint until it stops firing",
        site: Site::Query(concat!(
            lint_attr!("attribute_item", "expect"),
            lint_attr!("inner_attribute_item", "expect")
        )),
    },
    Hatch {
        kind: "test-skip",
        level: Level::Low,
        what: "`#[ignore]` skips a test unless the run asks for ignored tests",
        site: Site::Query(r#"(attribute_item (attribute . (identifier) @_i (#eq? @_i "ignore"))) @hatch"#),
    },
    Hatch {
        kind: "unsafe",
        level: Level::High,
        what: "`unsafe` sets aside the compiler's memory-safety guarantees",
        site: Site::Query(UNSAFE),
    },
    Hatch {
        kind: "cfg-off",
        level: Level::Low,
        what: "a `cfg` that is never true: the code is never compiled, linted or tested",
        site: Site::Node(is_cfg_off),
    },
];

// Declaring an `unsafe trait` or an `unsafe fn` in a trait states a contract;
// a body or an impl is where the guarantee is set aside, and so is an `unsafe
// fn`, whose whole body is an unsafe block.
const UNSAFE: &str = r#"
(unsafe_block) @hatch
(function_item (function_modifiers "unsafe") @hatch)
(impl_item "unsafe" @hatch)
"#;

/// `#[cfg(any())]` and `#[cfg(not(all()))]`: the idioms for "never".
fn is_cfg_off(node: &Node, text: &str) -> bool {
    if node.kind() != "attribute" {
        return false;
    }
    let name = node.named_child(0).filter(|n| n.kind() == "identifier");
    let args: String =
        node.child_by_field_name("arguments").map_or("", |a| text_of(&a, text)).split_whitespace().collect();
    name.is_some_and(|n| text_of(&n, text) == "cfg") && matches!(args.as_str(), "(any())" | "(not(all()))")
}

/// `std::env::var("X")`, `env::var_os("X")`, `env!("X")`, `option_env!("X")`.
/// A bare `var("X")` is not one: `var` names too much else to be a read.
macro_rules! env_read {
    () => {
        r#"[
  (call_expression
    function: (scoped_identifier) @_f
    arguments: (arguments . (string_literal (string_content) @name))
    (#match? @_f "^(::)?(std::)?env::var(_os)?$"))
  (macro_invocation
    macro: [(identifier) (scoped_identifier)] @_m
    (token_tree . (string_literal (string_content) @name))
    (#match? @_m "^(::)?(std::)?(option_)?env$"))
]"#
    };
}

const ENV_READS: &str = env_read!();

/// A string the fallback is made of: as written, `"v".into()` (any method on
/// it), or `String::from("v")` (any path called with it alone).
macro_rules! literal_value {
    () => {
        r#"[
  (string_literal) @value
  (raw_string_literal) @value
  (call_expression function: (field_expression value: [(string_literal) (raw_string_literal)] @value))
  (call_expression function: (scoped_identifier) arguments: (arguments . [(string_literal) (raw_string_literal)] @value .))
]"#
    };
}

/// `$receiver.unwrap_or…($fallback)`. One pattern per shape: written as one
/// pattern with the shapes as alternatives, tree-sitter missed the plainest
/// (`env::var("A").unwrap_or("a")`).
macro_rules! env_default {
    ($receiver:expr, $fallback:expr) => {
        concat!(
            "(call_expression function: (field_expression value: ",
            $receiver,
            r#" field: (field_identifier) @_u) arguments: (arguments . "#,
            $fallback,
            r#" .) (#match? @_u "^unwrap_or(_else)?$"))
"#
        )
    };
}

macro_rules! adapted {
    () => {
        concat!(
            "(call_expression function: (field_expression value: ",
            env_read!(),
            r#" field: (field_identifier) @_a) (#match? @_a "^(ok|as_deref)$"))"#
        )
    };
}

macro_rules! closure {
    () => {
        concat!("(closure_expression body: ", literal_value!(), ")")
    };
}

// `.unwrap_or("v")` or `.unwrap_or_else(|_| "v".into())`, straight on the
// read or through `.ok()` / `.as_deref()`. `.unwrap_or_default()` is not one:
// its fallback is empty, never a deploy-specific value.
const ENV_DEFAULTS: &str = concat!(
    env_default!(env_read!(), literal_value!()),
    env_default!(env_read!(), closure!()),
    env_default!(adapted!(), literal_value!()),
    env_default!(adapted!(), closure!()),
);

/// Between the quotes: a prefix (`b`, `r`, `br`) and a raw string's `#`s are
/// outside it.
pub(super) fn literal(node: &Node, text: &str) -> Option<(usize, usize)> {
    if !matches!(node.kind(), "string_literal" | "raw_string_literal") {
        return None;
    }
    let source = text_of(node, text);
    let quote = source.find('"')?;
    let hashes = source.get(..quote)?.matches('#').count();
    inside(node, quote.checked_add(1)?, hashes.checked_add(1)?)
}

fn assignment<'t>(node: &Node<'t>, text: &str) -> Option<Pair<'t>> {
    let (target, value) = match node.kind() {
        "let_declaration" => ("pattern", "value"),
        "const_item" | "static_item" => ("name", "value"),
        "field_initializer" => ("field", "value"),
        "assignment_expression" => ("left", "right"),
        _ => return None,
    };
    let target = node.child_by_field_name(target)?;
    // `self.token = …` assigns `token`.
    let target = if target.kind() == "field_expression" { target.child_by_field_name("field")? } else { target };
    let value = node.child_by_field_name(value)?;
    (!in_test(node, text)).then_some((target, value))
}

fn comparison<'t>(node: &Node<'t>, text: &str) -> Option<Pair<'t>> {
    if node.kind() != "binary_expression" {
        return None;
    }
    let op = node.child_by_field_name("operator")?;
    if !matches!(op.kind(), "==" | "!=") || in_test(node, text) {
        return None;
    }
    Some((node.child_by_field_name("left")?, node.child_by_field_name("right")?))
}

/// A node kind, what makes one of them a handler, and what it does wrong.
type Rule = (&'static str, fn(&Node, &str) -> bool, Fault, &'static str);

/// What in Rust drops an error: `let _ = call();`, `call().ok();` as a
/// statement, an empty `if let Err(_) = … {}`, an `Err(_) => {}` arm. Each is
/// medium, as an empty `catch` is. `catch_unwind` is the broad catch: a panic
/// is a bug, and it catches every one. The first rule that holds is the one.
static RULES: &[Rule] = &[
    (
        "let_declaration",
        |n, _| discards(n),
        Fault::Swallowed,
        "`let _ =` discards what the call returns: an error in it goes without a trace",
    ),
    ("expression_statement", drops_ok, Fault::Swallowed, "`.ok();` turns the error into a `None` and drops it"),
    ("if_expression", empty_if_err, Fault::Swallowed, "an empty `if let Err(…)`: the error is matched and discarded"),
    ("match_arm", empty_err_arm, Fault::Swallowed, "an empty `Err(…)` arm: the error is matched and discarded"),
    (
        "match_arm",
        answers::masks,
        Fault::Masked,
        "an `Err(…)` arm that answers `Ok` with a default: the failure reads as success",
    ),
    ("match_arm", answers::logs_and_rethrows_arm, Fault::LogRethrow, LOG_RETHROW),
    ("call_expression", answers::logs_and_rethrows_map, Fault::LogRethrow, LOG_RETHROW),
    (
        "call_expression",
        is_catch_unwind,
        Fault::Broad,
        "`catch_unwind` catches every panic; a panic is a bug, not a failure to handle",
    ),
];

fn handler(node: &Node, text: &str) -> Option<Handler> {
    let &(_, _, fault, message) = RULES.iter().find(|(kind, holds, ..)| node.kind() == *kind && holds(node, text))?;
    if in_test(node, text) {
        return None;
    }
    // A broad catch is the call, whatever the closure holds; a `.map_err` is
    // what follows its receiver; anything else is the handler as written.
    let from = match node.kind() {
        "call_expression" if fault == Fault::Broad => node.child_by_field_name("function")?.byte_range(),
        "call_expression" => {
            node.child_by_field_name("function")?.child_by_field_name("field")?.start_byte()..node.end_byte()
        }
        _ => node.byte_range(),
    };
    Some(Handler {
        fault,
        // Logging twice is noise, not a lost error.
        level: if fault == Fault::LogRethrow { Level::Low } else { Level::Medium },
        message: message.to_owned(),
        // An arm's trailing comma is layout.
        key: key_of(text.get(from).unwrap_or_default().trim_end_matches(',')),
        row: node.start_position().row,
        why: (reason_above(node).unwrap_or(node.start_byte()), node.end_byte()),
    })
}

const LOG_RETHROW: &str =
    "the handler only logs and rethrows: let the error go on, and log it once where it is handled";

/// `let _ = f();`, `let _ = f().await;`: the result of a call bound to nothing.
/// A name, even `_guard`, keeps the value; `f()?` hands the error on; a macro
/// (`let _ = write!(s, …)` into a `String`) is mostly one that cannot fail.
fn discards(node: &Node) -> bool {
    let pattern = node.child_by_field_name("pattern").is_some_and(|p| p.kind() == "_");
    let value = node.child_by_field_name("value");
    let value = match value {
        Some(v) if v.kind() == "await_expression" => v.named_child(0),
        v => v,
    };
    pattern && value.is_some_and(|v| v.kind() == "call_expression")
}

/// `x.ok();`: a trailing `x.ok()` without the `;` is the block's value, kept.
fn drops_ok(node: &Node, text: &str) -> bool {
    let ends = node.child(node.child_count().saturating_sub(1)).is_some_and(|c| c.kind() == ";");
    let call = node.named_child(0).filter(|c| c.kind() == "call_expression");
    let method = call.and_then(|c| c.child_by_field_name("function")).and_then(|f| f.child_by_field_name("field"));
    let no_args = call.and_then(|c| c.child_by_field_name("arguments")).is_some_and(|a| a.named_child_count() == 0);
    ends && no_args && method.is_some_and(|m| text_of(&m, text) == "ok")
}

/// `if let Err(_) = f() {}` with nothing in the body and no `else`. An `if let
/// Ok(v) = f() { … }` drops its error too, but the success is the point there,
/// and the missing `else` is in plain sight: not counted.
fn empty_if_err(node: &Node, text: &str) -> bool {
    let condition = node.child_by_field_name("condition").filter(|c| c.kind() == "let_condition");
    let err = condition.and_then(|c| c.child_by_field_name("pattern")).is_some_and(|p| is_err(&p, text));
    let empty = node.child_by_field_name("consequence").is_some_and(|b| statements(&b).is_empty());
    err && empty && node.child_by_field_name("alternative").is_none()
}

/// `Err(_) => {}`, `Err(e) => ()`. An arm that maps the error to a value
/// (`Err(_) => None`) or moves on (`continue`) is the narrow handler doing its
/// job, as `except KeyError: return None` is.
fn empty_err_arm(node: &Node, text: &str) -> bool {
    let pattern = node.child_by_field_name("pattern").and_then(|p| p.named_child(0));
    let value = node.child_by_field_name("value");
    let empty = value.is_some_and(|v| match v.kind() {
        "block" => statements(&v).is_empty(),
        "unit_expression" => true,
        _ => false,
    });
    empty && pattern.is_some_and(|p| is_err(&p, text))
}

/// `Err(…)` or `Result::Err(…)`, whatever it binds.
fn is_err(pattern: &Node, text: &str) -> bool {
    let name = pattern.child_by_field_name("type").map_or("", |t| text_of(&t, text));
    pattern.kind() == "tuple_struct_pattern" && (name == "Err" || name.ends_with("::Err"))
}

fn is_catch_unwind(node: &Node, text: &str) -> bool {
    let name = node.child_by_field_name("function").map_or("", |f| text_of(&f, text));
    name == "catch_unwind" || name.ends_with("::catch_unwind")
}

/// Where a comment on the line above the statement holding `node` starts:
/// Rust writes the reason for a discard there, as it does a `// SAFETY:`.
fn reason_above(node: &Node) -> Option<usize> {
    let mut stmt = *node;
    while let Some(parent) = stmt.parent() {
        if matches!(parent.kind(), "block" | "match_block" | "declaration_list" | "source_file") {
            break;
        }
        stmt = parent;
    }
    let above = stmt.prev_sibling().filter(|p| p.kind().ends_with("comment"))?;
    (above.end_position().row.saturating_add(1) >= stmt.start_position().row).then(|| above.start_byte())
}

/// Inside a `#[test]` function, a `#[cfg(test)]` item, or a module opened with
/// `#![cfg(test)]`.
pub(super) fn in_test(node: &Node, text: &str) -> bool {
    let mut at = Some(*node);
    while let Some(n) = at {
        if attributes(n.prev_sibling(), Node::prev_sibling, "attribute_item").iter().any(|a| is_test(a, text)) {
            return true;
        }
        if matches!(n.kind(), "source_file" | "declaration_list")
            && attributes(n.named_child(0), Node::next_named_sibling, "inner_attribute_item")
                .iter()
                .any(|a| is_test(a, text))
        {
            return true;
        }
        at = n.parent();
    }
    false
}

/// The run of `kind` attributes from `first`, stepping with `next`; comments
/// between them do not end it.
fn attributes<'t>(first: Option<Node<'t>>, next: fn(&Node<'t>) -> Option<Node<'t>>, kind: &str) -> Vec<Node<'t>> {
    let mut out = Vec::new();
    let mut at = first;
    while let Some(n) = at {
        if n.kind() == kind {
            out.push(n);
        } else if !n.kind().ends_with("comment") {
            break;
        }
        at = next(&n);
    }
    out
}

/// `#[test]`, `#[tokio::test]` and the like, `#[cfg(test)]`.
fn is_test(item: &Node, text: &str) -> bool {
    let attribute = item.named_child(0).filter(|a| a.kind() == "attribute");
    let source: String = attribute.map_or("", |a| text_of(&a, text)).split_whitespace().collect();
    source == "test" || source.ends_with("::test") || source == "cfg(test)"
}

mod answers;
#[cfg(test)]
mod tests;
