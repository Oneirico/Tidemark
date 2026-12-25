//! A JavaScript test that asserts only when something is thrown (#223, see
//! ../../testing.rs, `Hollow`): in a `catch`, or in the function given to a
//! promise's `.catch(…)`. Nothing thrown, nothing asserted.
use std::collections::HashSet;

use tree_sitter::Node;

use super::caught::{ASSERTING, SIGNALS, params, starts};
use crate::lang::text_of;

/// Matchers that hold for no error at all: the handler says that nothing may
/// be thrown, and a test that throws nothing is right to pass.
const DENIES: &[&str] = &["not", "toBeFalsy", "toBeUndefined", "toBeNull", "ifError"];

/// Whether every assertion (`sites`) is in a handler, and nothing else in
/// `body` fails the test when that does not run.
pub(super) fn on_error(body: Node, sites: &[Node], text: &str) -> bool {
    let written = text.get(body.byte_range()).unwrap_or_default();
    if sites.is_empty() || !written.contains("catch") {
        return false;
    }
    let mut plain = HashSet::new();
    if let Some(function) = body.parent() {
        params(function, text, &mut plain);
    }
    // `done`, or ava's `t` and its `t.plan(1)`: the runner is told, or counts.
    if !plain.is_empty() {
        return false;
    }
    if sites.iter().any(|s| in_a_loop(*s, body, text)) {
        return false;
    }
    let sites: HashSet<usize> = sites.iter().map(Node::id).collect();
    let mut todo = vec![(body, Place { handling: false, aside: false })];
    while let Some((at, place)) = todo.pop() {
        let site = sites.contains(&at.id());
        let passes =
            if place.handling { ends(at, text) || site && denies(at, text) } else { site || fails(at, place, text) };
        if passes {
            return false;
        }
        within(at, place, text, &mut todo);
    }
    // Asked last, of the few files that come this far: it may stand in a `beforeEach`.
    !text.contains(".assertions(") && !text.contains(".hasAssertions(")
}

#[derive(Clone, Copy)]
struct Place {
    /// In a handler.
    handling: bool,
    /// In a function that is kept or made a mock: what it throws is for
    /// another to catch.
    aside: bool,
}

fn within<'t>(at: Node<'t>, place: Place, text: &str, todo: &mut Vec<(Node<'t>, Place)>) {
    let aside = place.aside || is_function(at) && !runs_here(at, text);
    let handler = handler_of(at, text).map(|h| h.id());
    let mut cursor = at.walk();
    for child in at.named_children(&mut cursor) {
        todo.push((child, Place { handling: place.handling || handler == Some(child.id()), aside }));
    }
}

/// What runs when `node` meets an error: a `try`'s `catch`, or the arguments
/// of `.catch(…)`.
fn handler_of<'t>(node: Node<'t>, text: &str) -> Option<Node<'t>> {
    match node.kind() {
        "try_statement" => node.child_by_field_name("handler"),
        "call_expression" => {
            let property = node.child_by_field_name("function")?.child_by_field_name("property")?;
            (text_of(&property, text) == "catch").then(|| node.child_by_field_name("arguments")).flatten()
        }
        _ => None,
    }
}

/// Whether `node` is in a loop of the test's own. Over many inputs, "whatever
/// is thrown is one of ours" is a fair thing to say, and that some throw
/// nothing is no fault.
fn in_a_loop(node: Node, body: Node, text: &str) -> bool {
    let mut at = node;
    while at.id() != body.id() {
        if is_loop(at, text) {
            return true;
        }
        let Some(parent) = at.parent() else { return false };
        at = parent;
    }
    false
}

fn is_loop(node: Node, text: &str) -> bool {
    match node.kind() {
        "for_statement" | "for_in_statement" | "while_statement" | "do_statement" => true,
        "call_expression" => node
            .child_by_field_name("function")
            .and_then(|f| f.child_by_field_name("property"))
            .is_some_and(|p| matches!(text_of(&p, text), "forEach" | "map")),
        _ => false,
    }
}

fn is_function(node: Node) -> bool {
    matches!(node.kind(), "arrow_function" | "function_expression" | "function_declaration" | "method_definition")
}

/// Whether a function is an argument of a call that may run it: `act(…)`,
/// `.then(…)`; not `vi.fn(…)`, `mockImplementation(…)` or `callsFake(…)`.
fn runs_here(function: Node, text: &str) -> bool {
    let call = function.parent().filter(|p| p.kind() == "arguments").and_then(|p| p.parent());
    let Some(callee) = call.and_then(|c| c.child_by_field_name("function")) else { return false };
    let last = callee.child_by_field_name("property").unwrap_or(callee);
    let name = text_of(&last, text);
    name != "fn" && !starts(name, &["mock", "callsfake", "stub", "spy"])
}

/// Whether `node`, which is no known assertion and in no handler, may fail the test.
fn fails(node: Node, place: Place, text: &str) -> bool {
    match node.kind() {
        "throw_statement" => !place.aside,
        // `.then(Promise.reject).catch(…)`: no error becomes one.
        "identifier" | "property_identifier" => !place.aside && text_of(&node, text) == "reject",
        "call_expression" => {
            let Some(callee) = node.child_by_field_name("function") else { return false };
            let last = callee.child_by_field_name("property").unwrap_or(callee);
            let name = text_of(&last, text);
            starts(name, &["fail"]) || name == "exit" || starts(name, ASSERTING)
        }
        _ => false,
    }
}

/// Whether `node`, in a handler, is what lets the test end: `done()`, `resolve()`.
fn ends(node: Node, text: &str) -> bool {
    node.kind() == "call_expression"
        && node
            .child_by_field_name("function")
            .is_some_and(|f| f.kind() == "identifier" && SIGNALS.contains(&text_of(&f, text)))
}

/// Whether the assertion `site`, in a handler, says that it must not run, or
/// what the error must not be: `expect(e).toBeFalsy()`, `expect(true).toBe(false)`.
fn denies(site: Node, text: &str) -> bool {
    let mut at = site;
    loop {
        at = match at.kind() {
            "call_expression" => {
                let Some(callee) = at.child_by_field_name("function") else { return false };
                if callee.kind() == "identifier" {
                    let first = at.child_by_field_name("arguments").and_then(|a| a.named_child(0));
                    return first.is_none_or(|a| {
                        matches!(a.kind(), "true" | "false" | "null" | "undefined" | "number" | "string")
                    });
                }
                callee
            }
            "member_expression" => {
                let name = at.child_by_field_name("property").map_or("", |p| text_of(&p, text));
                if DENIES.contains(&name) || starts(name, &["fail", "not", "doesnot", "unreachable"]) {
                    return true;
                }
                let Some(object) = at.child_by_field_name("object") else { return false };
                object
            }
            _ => return false,
        };
    }
}
