//! The `gates` capability for Rust (see ../gates.rs).
//!
//! - `dark-tests`: a test that returns early when a variable is unset
//!   (`if env::var("X").is_err() { return; }`, `let Ok(url) = env::var("X")
//!   else { return };`), and a bare `#[ignore]`, which skips unless the run
//!   passes `--ignored`: the flag stands where a variable would. An
//!   `#[ignore = "why"]` says why the test is run by hand, and is left to
//!   `escape-hatches`. A `#[cfg]` is not read: one that is never true is
//!   `escape-hatches`' `cfg-off`, and whether CI enables a feature is Cargo's
//!   to resolve (default features, `--all-features`, a crate depending on
//!   this one), which the text of the CI files cannot answer.
//! - `source-pins`: `include_str!`, `include_bytes!` and `fs::read*` of a
//!   literal path, asserted on with `assert!` and its family.
//! - `test-only-code` reads no Rust (`imports: None`): every module is
//!   reached by its parent's `mod`, a runtime file, whoever else uses it, so
//!   a graph of modules never finds one only tests reach. What only tests use
//!   in Rust is an item, and rustc's `dead_code` lint reports the
//!   crate-private ones in every build without `cfg(test)`.
//!
//! A macro's arguments are tokens, not expressions: inside `assert!(…)` a
//! call is a name followed by a bracketed group, and a macro a name followed
//! by `!` (see `callee`).
use tree_sitter::Node;

use crate::lang::functions::last_named;
use crate::lang::gates::{Callee, Gates, Reads, Skips, Value, descendants, first_named, sole_part};
use crate::lang::text_of;

pub(in crate::lang) static CAP: Option<&Gates> = Some(&Gates {
    value,
    string,
    callee,
    assignments: ASSIGNMENTS,
    top: &["const_item", "static_item"],
    skips: Some(&Skips { sites: SITES, runs_when_set: false, held }),
    reads: Some(&Reads { read, assertion, negated, loops: LOOPS }),
    imports: None,
});

const ASSIGNMENTS: &str = r"
(let_declaration pattern: (identifier) @name value: (_) @value)
(const_item name: (identifier) @name value: (_) @value)
(static_item name: (identifier) @name value: (_) @value)
";

/// An early `return` as a block's last statement, under an `if` or a
/// `let … else`; a bare `#[ignore]`.
const SITES: &str = r#"
(if_expression
  condition: (_) @cond
  consequence: (block [(expression_statement (return_expression)) (return_expression)] .))
(let_declaration
  alternative: (block [(expression_statement (return_expression)) (return_expression)] .)) @cond
(attribute_item (attribute . (identifier) @_ignore !value !arguments (#eq? @_ignore "ignore"))) @cond
"#;

const LOOPS: &str = "(for_expression pattern: (identifier) @name value: (_) @over)";

/// What a bare `#[ignore]` waits for: the flag that runs ignored tests.
const IGNORED: &str = "--ignored";

fn value<'t, 's>(node: Node<'t>, text: &'s str) -> Value<'t, 's> {
    match node.kind() {
        "identifier" | "boolean_literal" | "string_literal" => leaf(node, text),
        "parenthesized_expression" | "try_expression" | "await_expression" | "reference_expression" => {
            node.child_by_field_name("value").or_else(|| first_named(&node)).map_or(Value::Other, Value::Same)
        }
        "unary_expression" => match (node.child(0).map(|o| o.kind()), first_named(&node)) {
            (Some("!"), Some(x)) => Value::Not(x),
            (Some("*"), Some(x)) => Value::Same(x),
            _ => Value::Other,
        },
        "binary_expression" => binary(node, text),
        "call_expression" => call(node, text),
        // `option_env!("X")`: `None` when X was unset at build time.
        "macro_invocation" if macro_name(&node, text) == Some("option_env") => last_named(&node)
            .and_then(|t| first_named(&t))
            .and_then(|a| content(&a, text))
            .map_or(Value::Other, Value::Env),
        // `src.len`, `src[..n]`: text taken from the first.
        "field_expression" | "index_expression" => first_named(&node).map_or(Value::Other, Value::Derived),
        "let_declaration" | "attribute_item" => gate(node, text),
        _ => Value::Other,
    }
}

/// A name, or a literal that is falsy: `None`, `false`, `""`.
fn leaf<'t, 's>(node: Node<'t>, text: &'s str) -> Value<'t, 's> {
    match text_of(&node, text) {
        "None" | "false" => Value::Falsy,
        _ if string(node, text).is_some_and(|s| s.is_empty()) => Value::Falsy,
        name if node.kind() == "identifier" && !is_path_part(&node) => Value::Name(name),
        _ => Value::Other,
    }
}

/// A statement that is itself a gate: a `let … else`, which skips when its
/// value does not match (read as absent), and a bare `#[ignore]`.
fn gate<'t, 's>(node: Node<'t>, text: &'s str) -> Value<'t, 's> {
    let value = node.child_by_field_name("value");
    match node.child_by_field_name("alternative").and(value) {
        Some(value) => Value::Missing(value),
        None if is_bare_ignore(&node, text) => Value::Unset(IGNORED),
        None => Value::Other,
    }
}

/// `env` and `var` in `env::var`: a path, not a reference to a local.
fn is_path_part(node: &Node) -> bool {
    node.parent().is_some_and(|p| matches!(p.kind(), "scoped_identifier" | "macro_invocation"))
}

fn is_bare_ignore(node: &Node, text: &str) -> bool {
    let Some(attribute) = first_named(node).filter(|_| node.kind() == "attribute_item") else { return false };
    attribute.named_child_count() == 1 && attribute.named_child(0).is_some_and(|i| text_of(&i, text) == "ignore")
}

fn binary<'t, 's>(node: Node<'t>, text: &'s str) -> Value<'t, 's> {
    let field = |name: &str| node.child_by_field_name(name);
    let (Some(left), Some(op), Some(right)) = (field("left"), field("operator"), field("right")) else {
        return Value::Other;
    };
    let falsy = |n: Node| matches!(value(n, text), Value::Falsy);
    let other = if falsy(right) { Some(left) } else { falsy(left).then_some(right) };
    match op.kind() {
        "&&" => Value::And(left, right),
        "||" => Value::Or(left, right),
        "+" => Value::Join(left, right),
        "==" => other.map_or(Value::Other, Value::Missing),
        "!=" => other.map_or(Value::Other, Value::Same),
        _ => Value::Other,
    }
}

/// `env::var("X")` reads X; `.is_err()` holds when what it asks is absent,
/// `.is_ok()` when it is there; another method derives its value from the
/// receiver (`src.lines()`).
fn call<'t, 's>(node: Node<'t>, text: &'s str) -> Value<'t, 's> {
    let Some(function) = node.child_by_field_name("function") else { return Value::Other };
    let first = node.child_by_field_name("arguments").and_then(|a| first_named(&a));
    match function.kind() {
        "scoped_identifier" => {
            let path = function.child_by_field_name("path").map(|p| text_of(&p, text));
            let name = function.child_by_field_name("name").map(|n| text_of(&n, text));
            let env = path.is_some_and(|p| p == "env" || p.ends_with("::env"));
            match (env, name) {
                (true, Some("var" | "var_os")) => {
                    first.and_then(|a| content(&a, text)).map_or(Value::Other, Value::Env)
                }
                _ => Value::Other,
            }
        }
        "field_expression" => {
            let (Some(receiver), Some(method)) =
                (function.child_by_field_name("value"), function.child_by_field_name("field"))
            else {
                return Value::Other;
            };
            match text_of(&method, text) {
                "is_err" | "is_none" | "is_empty" => Value::Missing(receiver),
                "is_ok" | "is_some" | "ok" | "unwrap_or_default" => Value::Same(receiver),
                _ => Value::Derived(receiver),
            }
        }
        _ => Value::Other,
    }
}

/// The text of a plain string with one part: `"X"` → `X`.
fn content<'s>(node: &Node, text: &'s str) -> Option<&'s str> {
    sole_part(node, text, "string_literal", "string_content")
}

fn string(node: Node, text: &str) -> Option<String> {
    if !matches!(node.kind(), "string_literal" | "raw_string_literal") {
        return None;
    }
    let mut cursor = node.walk();
    let parts: Vec<Node> = node.named_children(&mut cursor).collect();
    Some(parts.iter().filter(|p| p.kind() == "string_content").map(|p| text_of(p, text)).collect())
}

/// The last name of the macro `node` invokes: `assert_eq` for `pretty_assertions::assert_eq!`.
fn macro_name<'s>(node: &Node, text: &'s str) -> Option<&'s str> {
    let name = node.child_by_field_name("macro")?;
    let last = name.child_by_field_name("name").unwrap_or(name);
    Some(text_of(&last, text))
}

fn callee<'s>(node: Node, text: &'s str) -> Option<Callee<'s>> {
    match node.kind() {
        "call_expression" => {
            let mut function = node.child_by_field_name("function")?;
            if function.kind() == "generic_function" {
                function = function.child_by_field_name("function")?;
            }
            let (name, qualified) = match function.kind() {
                "identifier" => (function, false),
                "scoped_identifier" => (function.child_by_field_name("name")?, true),
                "field_expression" => (function.child_by_field_name("field")?, true),
                _ => return None,
            };
            Some(Callee { name: text_of(&name, text), qualified })
        }
        "macro_invocation" => {
            let qualified = node.child_by_field_name("macro").is_some_and(|m| m.kind() == "scoped_identifier");
            Some(Callee { name: macro_name(&node, text)?, qualified })
        }
        // Inside a macro's tokens, a call is its arguments' group after a
        // name (`fs::read(…)`, `src.find(…)`) or after `name!` (`include_str!(…)`):
        // the group, so a read inside `parse(…)` has the parser above it.
        "token_tree" if node.parent().is_some_and(|p| p.kind() == "token_tree") => {
            let prev = node.prev_sibling()?;
            let name = if prev.kind() == "!" { prev.prev_sibling()? } else { prev };
            if name.kind() != "identifier" {
                return None;
            }
            let qualified = name.prev_sibling().is_some_and(|p| matches!(p.kind(), "::" | "."));
            Some(Callee { name: text_of(&name, text), qualified })
        }
        _ => None,
    }
}

/// A file's text, read at build time or at run time.
fn read(callee: &Callee) -> bool {
    matches!((callee.name, callee.qualified), ("include_str" | "include_bytes", _) | ("read_to_string" | "read", true))
}

fn assertion(node: Node, text: &str) -> bool {
    node.kind() == "macro_invocation"
        && macro_name(&node, text).is_some_and(|m| m.starts_with("assert") || m.starts_with("debug_assert"))
}

/// `assert!(!src.contains(…))`, `assert_eq!(src.contains(…), false)`: a `!`
/// that negates (not the one that makes a name a macro), or a `false`.
fn negated(node: Node, text: &str) -> bool {
    descendants(node).into_iter().any(|n| match n.kind() {
        "!" => {
            n.parent().is_some_and(|p| p.kind() == "token_tree")
                && n.prev_sibling().is_none_or(|p| p.kind() != "identifier")
        }
        "boolean_literal" => text_of(&n, text) == "false",
        _ => false,
    })
}

/// The tests a gate holds back: the test an `#[ignore]` sits on, or the test
/// that returns early — not a helper, whose early return skips no test.
fn held(cond: Node, text: &str) -> usize {
    let item = if cond.kind() == "attribute_item" {
        let mut at = cond.next_sibling();
        while let Some(n) = at.filter(|n| matches!(n.kind(), "attribute_item" | "line_comment" | "block_comment")) {
            at = n.next_sibling();
        }
        at
    } else {
        let mut at = cond.parent();
        while let Some(n) = at.filter(|n| n.kind() != "function_item") {
            at = n.parent();
        }
        at
    };
    let is_test = |n: Node| super::testing::CAP.is_some_and(|t| (t.definition)(n, text).is_some());
    usize::from(item.is_some_and(is_test))
}

#[cfg(test)]
mod tests;
