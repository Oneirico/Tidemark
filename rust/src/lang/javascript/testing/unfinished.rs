//! An assertion that is written and never made (#219, see ../../testing.rs,
//! `Hollow`): `expect(x);` has no matcher, and `expect(f).toHaveBeenCalled;`
//! does not call its one.
use std::collections::HashSet;

use tree_sitter::{Node, Tree};

use crate::lang::text::each_node;
use crate::lang::text_of;

/// What stands between `expect(…)` and its matcher.
const BETWEEN: &[&str] = &["not", "resolves", "rejects"];

/// The assertions that are a statement and stop short, by the id of their
/// whole chain. None where `expect` is the file's own function, or is never
/// used with anything after it: that one asserts by itself (`expect(got, 1)`).
pub(super) fn unfinished(tree: &Tree, text: &str) -> HashSet<usize> {
    let mut found = HashSet::new();
    let (mut goes_on, mut own) = (false, false);
    each_node(tree, |node| match node.kind() {
        "expression_statement" => found.extend(node.named_child(0).and_then(|said| short(said, text))),
        "member_expression" => goes_on |= node.child_by_field_name("object").is_some_and(|o| expects(o, text)),
        "function_declaration" => own |= is_expect(node.child_by_field_name("name"), text),
        "variable_declarator" => {
            let function = |v: Node| matches!(v.kind(), "arrow_function" | "function_expression");
            own |= node.child_by_field_name("value").is_some_and(function)
                && is_expect(node.child_by_field_name("name"), text);
        }
        _ => {}
    });
    if goes_on && !own { found } else { HashSet::new() }
}

/// The chain `said` is, awaited or not, when it makes no assertion.
fn short(said: Node, text: &str) -> Option<usize> {
    let chain = if said.kind() == "await_expression" { said.named_child(0)? } else { said };
    let mut at = chain;
    // The last member may be a matcher; chai's (`.to.be.true`) assert when read.
    let mut last = true;
    while at.kind() == "member_expression" {
        let property = text_of(&at.child_by_field_name("property")?, text);
        if !(BETWEEN.contains(&property) || last && is_matcher(property)) {
            return None;
        }
        last = false;
        at = at.child_by_field_name("object")?;
    }
    expects(at, text).then_some(chain.id())
}

/// `toBe`, `toHaveBeenCalled`; not chai's `to`.
fn is_matcher(name: &str) -> bool {
    name.strip_prefix("to").is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_uppercase()))
}

/// Whether `node` is `expect(…)`, `expect.soft(…)` or `expect.poll(…)`.
fn expects(node: Node, text: &str) -> bool {
    let Some(callee) = node.child_by_field_name("function").filter(|_| node.kind() == "call_expression") else {
        return false;
    };
    let property = callee.child_by_field_name("property").map(|p| text_of(&p, text));
    match property {
        Some("soft" | "poll") => is_expect(callee.child_by_field_name("object"), text),
        Some(_) => false,
        None => is_expect(Some(callee), text),
    }
}

fn is_expect(name: Option<Node>, text: &str) -> bool {
    name.is_some_and(|n| n.kind() == "identifier" && text_of(&n, text) == "expect")
}
