//! The `testing` capability for shell (see ../testing.rs): bats. A test is an
//! `@test "name" { … }` in a `.bats` file (`bats.rs`); bats runs its body
//! with `-e`, so a test command that fails fails the test: `[ "$status" -eq 0 ]`,
//! `[[ $output == *done* ]]`, `test -f out` assert, as do bats-assert's and
//! bats-file's `assert_*` and `refute_*` and bats-support's `fail`. `run`
//! only records what a command did; a test that runs and checks nothing
//! asserts nothing.
//!
//! Not read: mocks (a stub is a function or a file on `PATH`, not a call that
//! replaces one), a file written when missing, snapshots, run counts.
use tree_sitter::Node;

use super::functions::test_name;
use crate::lang::testing::{Asserts, Golden, Test, Testing};

pub(in crate::lang) static CAP: Option<&Testing> = Some(&Testing {
    definition,
    asserts: Some(&Asserts { query: ASSERTS, callee: CALLEE, trivial: TRIVIAL }),
    equality: EQUALITY,
    golden: Golden { missing: "", write: "" },
    sleeps: SLEEPS,
    snapshots: "",
    mocks: None,
    runs: None,
    hollow: None,
});

const ASSERTS: &str = r"
(command name: (command_name) @callee) @call
(test_command) @assert
";

const CALLEE: &str = r"^(?:assert\w*|refute\w*|fail|test)$";

/// A test of a constant: `[ 1 -eq 1 ]`, `[[ true ]]`, `assert true`.
const TRIVIAL: &str = r"^\[\[? (?:0 -eq 0|1 -eq 1|1|true) \]\]?$|^assert (?:true|:)$";

/// `[ "$output" = "done" ]`, and bats-assert's `assert_equal "$output" done`.
const EQUALITY: &str = r#"
(test_command
  (binary_expression left: (_) @left operator: _ @_eq right: (_) @right)
  (#any-of? @_eq "=" "==" "-eq")) @assert
(command
  name: (command_name) @_eq (#eq? @_eq "assert_equal")
  .
  argument: (_) @left
  .
  argument: (_) @right) @assert
"#;

/// A zero wait yields; it is not a sleep.
const SLEEPS: &str = r#"
(command
  name: (command_name) @_sleep (#eq? @_sleep "sleep")
  .
  argument: (_) @_s
  (#not-match? @_s "^[0.]+$")) @sleep
"#;

fn definition<'t>(node: Node<'t>, text: &str) -> Option<Test<'t>> {
    if node.kind() != "function_definition" {
        return None;
    }
    let name = test_name(&node, text)?;
    Some(Test { node, name: Some(name), body: node.child_by_field_name("body"), table: false })
}
