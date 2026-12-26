//! A Python test whose own `try` swallows every assertion in it (see
//! ../../testing.rs, `Hollow`).
use std::collections::HashSet;

use tree_sitter::Node;

use crate::lang::text_of;

/// What a statement that fails a test throws.
#[derive(Clone, Copy)]
pub(super) enum Thrown<'s> {
    /// `AssertionError`: `assert`, unittest's methods, numpy's functions.
    Assertion,
    /// Not an `Exception`: pytest's `fail`, `raises` and `warns` throw one of
    /// pytest's own, and `sys.exit` a `SystemExit`, so that
    /// `except Exception` lets them through.
    Base,
    Named(&'s str),
}

/// Whether nothing in `body` can fail the test: every assertion (`sites`) is
/// caught, and so is whatever else would fail it, in a handler or after it.
pub(super) fn caught(body: Node, sites: &[Node], text: &str, _names: &HashSet<&str>) -> bool {
    let site = |s: &Node| {
        let thrown = if text_of(s, text).starts_with("pytest.") { Thrown::Base } else { Thrown::Assertion };
        swallowed(*s, body, thrown, text)
    };
    if sites.is_empty() || !sites.iter().all(site) {
        return false;
    }
    let own = own_nodes(body);
    let swallows = |n: &Node| throws(*n, text).is_none_or(|t| swallowed(*n, body, t, text));
    own.iter().all(swallows) && !answers(&own, body, text)
}

/// Whether something reads what the test whose body this is returns.
pub(super) fn gives_an_answer(body: Node, text: &str) -> bool {
    answers(&own_nodes(body), body, text)
}

fn answers(own: &[Node], body: Node, text: &str) -> bool {
    own.iter().any(|n| gives_value(*n)) && answer_is_read(body, text)
}

/// `return False`, not `return` or `return None`.
fn gives_value(node: Node) -> bool {
    node.kind() == "return_statement" && node.named_child(0).is_some_and(|v| v.kind() != "none")
}

/// Whether the file reads what the test whose body this is returns, as a
/// script with a runner of its own does (`results.append(test_a())`,
/// `for run in [test_a, test_b]`). `test_a()` as a statement drops it.
fn answer_is_read(body: Node, text: &str) -> bool {
    let Some(name) = body.parent().and_then(|f| f.child_by_field_name("name")) else { return false };
    let mut root = name;
    while let Some(parent) = root.parent() {
        root = parent;
    }
    let called = text_of(&name, text);
    let mut todo = vec![root];
    while let Some(at) = todo.pop() {
        if at.kind() == "identifier" && text_of(&at, text) == called && !dropped(at, text) {
            return true;
        }
        let mut cursor = at.walk();
        todo.extend(at.named_children(&mut cursor));
    }
    false
}

/// Whether nothing reads an answer where `name` stands: its definition, or a
/// call that is a statement (`test_a()`, `self.test_a()`, `await test_a()`,
/// `asyncio.run(test_a())`).
fn dropped(name: Node, text: &str) -> bool {
    let mut at = name;
    while let Some(parent) = at.parent() {
        let passes = match parent.kind() {
            "function_definition" => return true,
            "expression_statement" => return at.kind() != "identifier",
            "attribute" | "await" | "argument_list" => true,
            "call" => parent
                .child_by_field_name("function")
                .is_some_and(|f| f.id() == at.id() || text_of(&f, text) == "asyncio.run"),
            _ => false,
        };
        if !passes {
            return false;
        }
        at = parent;
    }
    false
}

/// What `node` throws by itself, if it is a `raise` or a call that ends the test.
pub(super) fn throws<'s>(node: Node, text: &'s str) -> Option<Thrown<'s>> {
    match node.kind() {
        "raise_statement" => Some(match node.named_child(0) {
            Some(what) => {
                let name = what.child_by_field_name("function").unwrap_or(what);
                match text_of(&name, text) {
                    "AssertionError" => Thrown::Assertion,
                    other => Thrown::Named(other),
                }
            }
            // A handler that catches no assertion passes none on.
            None if rethrows_other(node, text) => return None,
            None => Thrown::Assertion,
        }),
        "call" => {
            let callee = text_of(&node.child_by_field_name("function")?, text);
            let last = callee.rsplit('.').next()?;
            // A helper named for it (`_fail(e)`, `fail_with(e)`) is taken at its word.
            let last = last.trim_start_matches('_');
            let ends = matches!(last, "fail" | "exit") || last.starts_with("fail_");
            (callee != "self.fail" && ends).then_some(Thrown::Base)
        }
        _ => None,
    }
}

/// Whether a bare `raise` stands in a handler that no assertion reaches.
fn rethrows_other(raise: Node, text: &str) -> bool {
    let mut at = raise;
    while let Some(parent) = at.parent() {
        if parent.kind() == "except_clause" {
            return !catches(parent, Thrown::Assertion, text);
        }
        at = parent;
    }
    false
}

/// Every node in `body` that runs when the test does: not what a function
/// or a class defined in it holds.
fn own_nodes(body: Node) -> Vec<Node> {
    let mut out = Vec::new();
    let mut todo = vec![body];
    while let Some(at) = todo.pop() {
        out.push(at);
        let mut cursor = at.walk();
        let inside = at.named_children(&mut cursor);
        todo.extend(inside.filter(|c| !matches!(c.kind(), "function_definition" | "class_definition" | "lambda")));
    }
    out
}

/// Whether a `try` in `body` catches what `node` throws. Only its own block
/// is covered: what its `else`, its `finally` or a handler throws gets out.
fn swallowed(node: Node, body: Node, thrown: Thrown, text: &str) -> bool {
    let mut at = node;
    while at.id() != body.id() {
        let Some(parent) = at.parent() else { return false };
        // A function defined in the test may run where nothing catches.
        if matches!(parent.kind(), "function_definition" | "lambda") {
            return false;
        }
        let covered =
            parent.kind() == "try_statement" && parent.child_by_field_name("body").is_some_and(|b| b.id() == at.id());
        if covered && catching(parent, thrown, text) {
            return true;
        }
        at = parent;
    }
    false
}

/// Whether a clause of `tried` catches `thrown`.
fn catching(tried: Node, thrown: Thrown, text: &str) -> bool {
    let mut cursor = tried.walk();
    tried.named_children(&mut cursor).any(|c| c.kind() == "except_clause" && catches(c, thrown, text))
}

fn catches(clause: Node, thrown: Thrown, text: &str) -> bool {
    let Some(value) = clause.child_by_field_name("value") else { return true };
    let named = if value.kind() == "as_pattern" { value.named_child(0).unwrap_or(value) } else { value };
    let mut cursor = clause.walk();
    let mut names: Vec<Node> = clause.children_by_field_name("value", &mut cursor).skip(1).collect();
    if matches!(named.kind(), "tuple" | "parenthesized_expression") {
        let mut cursor = named.walk();
        names.extend(named.named_children(&mut cursor));
    } else {
        names.push(named);
    }
    names.iter().any(|n| match (text_of(n, text), thrown) {
        ("BaseException", _) => true,
        ("Exception", Thrown::Assertion) => true,
        ("Exception", Thrown::Named(name)) => !matches!(name, "SystemExit" | "KeyboardInterrupt" | "BaseException"),
        ("AssertionError" | "self.failureException", Thrown::Assertion) => true,
        (name, Thrown::Named(other)) => name == other,
        _ => false,
    })
}
