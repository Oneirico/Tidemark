//! The `testing` capability for Julia (see ../testing.rs). A Julia test is an
//! assertion macro; `@testset` only groups them, so there is no body to judge.
use tree_sitter::Node;

use crate::lang::testing::{Golden, Test, Testing};
use crate::lang::text_of;

pub(in crate::lang) static CAP: Option<&Testing> = Some(&Testing {
    definition,
    asserts: None,
    equality: EQUALITY,
    golden: Golden { missing: MISSING, write: WRITE },
    sleeps: SLEEPS,
    snapshots: SNAPSHOTS,
    mocks: None,
    runs: None,
    hollow: None,
});

/// `@test a == b`, and `@test(a == b)`.
const EQUALITY: &str = r#"
(macrocall_expression
  (macro_identifier (identifier) @_test (#eq? @_test "test"))
  [(macro_argument_list . (binary_expression . (_) @left . (operator) @_eq . (_) @right .) .)
   (argument_list . (binary_expression . (_) @left . (operator) @_eq . (_) @right .) .)]
  (#eq? @_eq "==")) @assert
"#;

const MISSING: &str = r#"
(unary_expression
  (operator) @_not (#eq? @_not "!")
  (call_expression
    (identifier) @_isfile (#any-of? @_isfile "isfile" "ispath")
    (argument_list . (_) @path)))
"#;

const WRITE: &str = r#"
(call_expression (identifier) @_write (#eq? @_write "write")) @write
"#;

/// A zero wait yields to another task; it is not a sleep.
const SLEEPS: &str = r#"
(call_expression
  (identifier) @_sleep (#eq? @_sleep "sleep")
  (argument_list . [(integer_literal) (float_literal) (identifier) (field_expression)] @_s .)
  (#not-match? @_s "^[0_.]+$")) @sleep
"#;

const MACROS: &[&str] = &["test", "test_throws", "test_logs", "test_warn", "test_nowarn", "test_broken", "test_skip"];

fn definition<'t>(node: Node<'t>, text: &str) -> Option<Test<'t>> {
    if node.kind() != "macrocall_expression" {
        return None;
    }
    let mut cursor = node.walk();
    let macro_name = node.named_children(&mut cursor).find(|c| c.kind() == "macro_identifier")?;
    let name = text_of(&macro_name, text).trim_start_matches('@');
    MACROS.contains(&name).then_some(Test { node, name: None, body: None, table: false })
}

/// ReferenceTests' `@test_reference`.
const SNAPSHOTS: &str = r#"
(macrocall_expression
  (macro_identifier (identifier) @_m (#eq? @_m "test_reference"))) @snapshot
"#;

#[cfg(test)]
mod tests;
