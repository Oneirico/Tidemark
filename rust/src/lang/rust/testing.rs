//! The `testing` capability for Rust (see ../testing.rs). A test is a `fn`
//! under a test attribute, found by the attribute and not by its name: libtest
//! collects `#[test] fn works()`, and ignores `fn test_works()` without one.
//!
//! A macro's arguments are a token tree, not expressions, so an equality's
//! sides are found only when each is one token or one bracketed group
//! (`assert_eq!(x, x)`, `assert_eq!(MAX, 4)`); `assert_eq!(f(x), f(x))` has
//! no node for either side, and is not read rather than read wrongly.
//!
//! A mock is a value the test makes: mockall's `MockStore::new()` (from
//! `#[automock]` or `mock!`), faux's `Store::faux()`. A mock's declaration is
//! not one; it is made where a test uses it. `test-mocks` judges a Rust test
//! on its assertions and its count, never on its subject: a mock names no
//! module, and a `tests.rs` is named after none. A mockall expectation with
//! a count (`.times(1)`, `.once()`, `.never()`) fails the test when unmet, on
//! drop or at `.checkpoint()`, so it asserts; one without is a stub.
use tree_sitter::Node;

use crate::lang::testing::{Asserts, Golden, Mocks, Test, Testing};
use crate::lang::text_of;

pub(in crate::lang) static CAP: Option<&Testing> = Some(&Testing {
    definition,
    asserts: Some(&Asserts { query: ASSERTS, callee: CALLEE, trivial: TRIVIAL }),
    equality: EQUALITY,
    golden: Golden { missing: MISSING, write: WRITE },
    sleeps: SLEEPS,
    snapshots: SNAPSHOTS,
    mocks: Some(&Mocks {
        calls: CALLS,
        callee: MOCKS,
        on_mock: ON_MOCK,
        bindings: BINDINGS,
        member: None,
        spies: None,
        wraps: None,
        restores: RESTORES,
    }),
    runs: Some(RUNS),
    hollow: None,
});

/// Macros, and calls: a call reaches the file's own helpers that assert.
const ASSERTS: &str = r"
(macro_invocation macro: (_) @callee) @call
(call_expression function: (_) @callee) @call
";

/// `assert!` and its family, from std or a crate (`pretty_assertions::assert_eq!`,
/// `insta::assert_snapshot!`, assert_cmd's `.assert()`), and `panic!` or
/// `unreachable!` in a branch the test must not reach. `.unwrap()` and `?` are
/// not here: a test that only unwraps proves that the code did not fail, which
/// is what `none` reports in every language.
/// A mockall expectation with a count, and `.checkpoint()`, which checks them.
const CALLEE: &str = r"(?:^|::|\.)(?:debug_)?assert\w*$|^(?:(?:std|core)::)?(?:panic|unreachable)$|\.expect_\w+\(.*\)\.(?:times|once|never)$|^\w+\.checkpoint$";

/// `.times(..)` and `.times(0..)` are met by no call at all: a stub, not a check.
const TRIVIAL: &str =
    r"^(?:[\w:]*::)?(?:debug_)?assert! ?\( ?true ?(?:,.*)?\)$|\.expect_\w+\(.*\)\.times\( ?0? ?\.\. ?\)";

/// Every call outside a macro's tokens, where a call is not a node.
const CALLS: &str = "(call_expression function: (_) @callee arguments: (arguments) @args)";

/// mockall's generated `MockStore::new()` and `::default()`, a path or
/// generic arguments before it (`MockStore::<u8>::new()`); faux's
/// `Store::faux()`. Not `Mockito`, nor a server some crate calls `MockServer`
/// and starts: it serves requests, it replaces nothing in the code.
const MOCKS: &str = r"^(?:\w+::)*Mock[A-Z0-9_]\w*(?:::<.*>)?::(?:new|default)$|^(?:\w+::)*[A-Z]\w*(?:::<.*>)?::faux$";

/// An expectation on a mock, or the checkpoint that verifies them.
const ON_MOCK: &str = r"\.expect_\w+\(|^\w+\.checkpoint\(\)";

/// What a file imports. A Rust mock names no module, so this only finds what
/// a test file is named after; nothing it mocks is ever matched against it.
const BINDINGS: &str = "(use_declaration argument: (scoped_identifier) @module)";

/// Nothing puts a Rust mock back: it was passed in, not patched over.
const RESTORES: &str = r"^$";

/// One side, as a regular expression inside a query string: a name, a number,
/// a string or char literal, or one bracketed group. An anchor skips unnamed
/// tokens, so the pattern alone would read `assert_eq!(x, -x)` as `x` and `x`;
/// spelling out the whole argument list keeps each side to the node captured.
macro_rules! side {
    () => {
        r#"(?:[A-Za-z_]\\w*|\\d[\\w.]*|\"(?:[^\"\\\\]|\\\\.)*\"|'(?:[^'\\\\]|\\\\.)*'|\\([^()]*\\)|\\[[^\\[\\]]*\\])"#
    };
}

/// `assert_eq!(a, b, …)` and `assert!(a == b, …)`, each side one node.
const EQUALITY: &str = concat!(
    r#"
(macro_invocation
  macro: [(identifier) @_eq (scoped_identifier name: (identifier) @_eq)]
  (#any-of? @_eq "assert_eq" "debug_assert_eq")
  (token_tree . "(" . (_) @left . "," . (_) @right) @_args
  (#match? @_args "^\\(\\s*"#,
    side!(),
    r#"\\s*,\\s*"#,
    side!(),
    r#"\\s*(?:,[\\s\\S]*)?\\)$")) @assert
(macro_invocation
  macro: [(identifier) @_eq (scoped_identifier name: (identifier) @_eq)]
  (#any-of? @_eq "assert" "debug_assert")
  (token_tree . "(" . (_) @left . "==" . (_) @right) @_args
  (#match? @_args "^\\(\\s*"#,
    side!(),
    r#"\\s*==\\s*"#,
    side!(),
    r#"\\s*(?:,[\\s\\S]*)?\\)$")) @assert
"#
);

/// `!path.exists()`, `!Path::new(p).is_file()`.
const MISSING: &str = r#"
(unary_expression
  "!"
  (call_expression
    function: (field_expression
      value: (_) @path
      field: (field_identifier) @_exists (#any-of? @_exists "exists" "is_file" "try_exists"))
    arguments: (arguments) @_none (#eq? @_none "()")))
"#;

/// `fs::write(…)`, `std::fs::write(…)`, `File::create(…)`.
const WRITE: &str = r#"
(call_expression
  function: (scoped_identifier
    path: (_) @_fs (#match? @_fs "(^|::)fs$")
    name: (identifier) @_write (#eq? @_write "write"))) @write
(call_expression
  function: (scoped_identifier
    path: (_) @_file (#match? @_file "(^|::)File$")
    name: (identifier) @_create (#eq? @_create "create"))) @write
"#;

/// proptest's case count: `ProptestConfig::with_cases(n)`, its `cases`
/// field, and test-strategy's `#[proptest(cases = n)]`; inside `proptest!`,
/// where they are tokens, as much as outside. Not `PROPTEST_CASES`, which CI
/// sets.
const RUNS: &str = r#"
(call_expression
  function: [(identifier) @name (scoped_identifier name: (identifier) @name)] (#eq? @name "with_cases")
  arguments: (arguments . (integer_literal) @runs .))
(token_tree (identifier) @name (#eq? @name "with_cases") . (token_tree . (integer_literal) @runs .))
(struct_expression
  name: [(type_identifier) @_config (scoped_type_identifier name: (type_identifier) @_config)]
  (#eq? @_config "ProptestConfig")
  body: (field_initializer_list
    (field_initializer field: (field_identifier) @name (#eq? @name "cases") value: (integer_literal) @runs)))
(token_tree
  (identifier) @_config (#eq? @_config "ProptestConfig") .
  (token_tree (identifier) @name (#eq? @name "cases") . ":" . (integer_literal) @runs))
(attribute
  (identifier) @_proptest (#eq? @_proptest "proptest")
  arguments: (token_tree (identifier) @name (#eq? @name "cases") . "=" . (integer_literal) @runs))
"#;

/// `thread::sleep(…)`, `tokio::time::sleep(…)`, a bare imported `sleep(…)`;
/// keyed from `sleep`, so the import style does not change the key. A zero
/// duration yields to another thread or task; it is not a sleep.
const SLEEPS: &str = r#"
(call_expression
  function: [
    (identifier) @_sleep
    (scoped_identifier name: (identifier) @_sleep @from)
  ] (#eq? @_sleep "sleep")
  arguments: (arguments . (_) @_d .)
  (#not-match? @_d "^(?:[\\w:]*::)?Duration::(?:ZERO|from_\\w+\\(\\s*0[0_]*(?:\\.[0_]*)?(?:_?[uif]\\d+)?\\s*\\)|new\\(\\s*0[0_]*(?:_?u\\d+)?\\s*,\\s*0[0_]*(?:_?u\\d+)?\\s*\\))$")) @sleep
"#;

/// Attributes that make a `fn` a test: `#[test]` and any `…::test` (tokio,
/// async-std, sqlx, test-log), and the generators whose cases libtest runs
/// (`#[test_case(…)]`, `#[rstest]`). Each is one definition, however many cases.
const TESTS: &[&str] = &["test", "test_case", "rstest", "wasm_bindgen_test"];

/// A test run once per case its attributes list (`#[test_case(…)]`, rstest's `#[case(…)]`).
const TABLES: &[&str] = &["test_case", "case"];

/// It asserts by its attribute: the body is expected to panic, so the body has
/// nothing more to show, and `test-assertions` does not judge it.
const SHOULD_PANIC: &str = "should_panic";

fn definition<'t>(node: Node<'t>, text: &str) -> Option<Test<'t>> {
    if node.kind() != "function_item" || !collected(node) {
        return None;
    }
    let attributes = attributes(node, text);
    if !attributes.iter().any(|a| TESTS.contains(&a.rsplit("::").next().unwrap_or(a.as_str()))) {
        return None;
    }
    let name = text_of(&node.child_by_field_name("name")?, text);
    let panics = attributes.iter().any(|a| a == SHOULD_PANIC);
    let body = node.child_by_field_name("body").filter(|_| !panics);
    let table = attributes.iter().any(|a| TABLES.contains(&a.rsplit("::").next().unwrap_or(a.as_str())));
    Some(Test { node, name: Some(qualified(node, name, text)), body, table })
}

/// libtest collects a file's and a module's functions, not a `fn` nested in
/// another's body, nor a method.
fn collected(node: Node) -> bool {
    node.parent().is_some_and(|p| match p.kind() {
        "source_file" => true,
        "declaration_list" => p.parent().is_some_and(|m| m.kind() == "mod_item"),
        _ => false,
    })
}

/// The paths of the outer attributes on `node`: siblings before it, across
/// doc comments, without their arguments.
fn attributes(node: Node, text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut at = node.prev_sibling();
    while let Some(sibling) = at {
        match sibling.kind() {
            "line_comment" | "block_comment" => {}
            "attribute_item" => {
                let path = sibling.named_child(0).and_then(|a| a.named_child(0));
                if let Some(path) = path {
                    out.push(text_of(&path, text).split_whitespace().collect());
                }
            }
            _ => break,
        }
        at = sibling.prev_sibling();
    }
    out
}

/// `tests::works`: the inline modules it sits in, as `cargo test` prints it
/// after the file's own path — so two `mod`s of one file may each have a
/// `works`, and each key stays its own.
fn qualified<'s>(node: Node, name: &'s str, text: &'s str) -> String {
    let mut parts = vec![name];
    let mut at = node.parent();
    while let Some(holder) = at {
        if let Some(m) = holder.child_by_field_name("name").filter(|_| holder.kind() == "mod_item") {
            parts.push(text_of(&m, text));
        }
        at = holder.parent();
    }
    parts.reverse();
    parts.join("::")
}

/// insta's `assert_snapshot!`, `assert_debug_snapshot!`, `assert_json_snapshot!`, ….
const SNAPSHOTS: &str = r#"
(macro_invocation
  macro: [(identifier) @_m (scoped_identifier name: (identifier) @_m)]
  (#match? @_m "^assert_\\w*snapshot$")) @snapshot
"#;

#[cfg(test)]
mod tests;
