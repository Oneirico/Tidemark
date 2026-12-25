//! The `testing` capability for Go (see ../testing.rs): `go test`'s own
//! conventions, and testify's `assert`/`require`, the assertion library most
//! Go suites use.
//!
//! A test is a top-level `func TestX(t *testing.T)` or `func FuzzX(f
//! *testing.F)`: what `go test` runs. A subtest (`t.Run("name", …)`) is part
//! of the test holding it, which is table-driven when it runs one per row of
//! a `for … range`. Benchmarks and examples are not tests: one measures, the
//! other documents.
//!
//! Mocks are gomock's and testify's. Go patches nothing by name: a test
//! double is a value the test makes and passes in (`NewMockStore(ctrl)`,
//! `&MockStore{}`), so every mock is a stand-in made from nothing, and
//! `test-mocks` judges a Go test on its assertions and its count, never on
//! its subject. A mock's type declaration (`struct { mock.Mock }`) is not a
//! mock: it is made where a test uses it.
//!
//! A golden file is self-written when the test writes it on finding it
//! missing (`if _, err := os.Stat(p); os.IsNotExist(err)`). Not when an
//! `-update` flag is set: a person asked for that, and reviews the diff.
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

const ASSERTS: &str = "(call_expression function: (_) @callee) @call";

/// The `testing` methods that fail a test, on the receiver names Go code
/// gives it, and testify's packages and a suite's `s.Require().…`. A mock's
/// expectation fails the test too: gomock's `.EXPECT()` when it is not met,
/// testify's `AssertExpectations` and its kin.
const CALLEE: &str = r"^(?:t|tb|tt|b|f)\.(?:Error|Errorf|Fatal|Fatalf|Fail|FailNow)$|^(?:assert|require)\.\w+$|^\w+\.(?:Assert|Require)\(\)\.\w+$|\.EXPECT\(\)\.\w+|^[\w.]+\.(?:AssertExpectations|AssertCalled|AssertNotCalled|AssertNumberOfCalls)$|^mock\.AssertExpectationsForObjects$";

/// gomock's `.AnyTimes()` is met by no call at all: a stub, not a check.
const TRIVIAL: &str = r"^(?:assert|require)\.True\( ?\w+ ?, ?true ?[,)]|^(?:assert|require)\.False\( ?\w+ ?, ?false ?[,)]|\.EXPECT\(\).*\.AnyTimes\(\)$";

/// testify's `Equal(t, want, got)`, as a package function or on a value
/// made by `assert.New(t)`.
const EQUALITY: &str = r#"
(call_expression
  function: (selector_expression
    operand: (identifier) @_pkg (#any-of? @_pkg "assert" "require")
    field: (field_identifier) @_eq (#any-of? @_eq "Equal" "EqualValues" "Exactly"))
  arguments: (argument_list . (_) . (_) @left . (_) @right)) @assert
"#;

/// A zero wait yields to the scheduler; it is not a sleep.
const SLEEPS: &str = r#"
(call_expression
  function: (selector_expression
    operand: (identifier) @_time (#eq? @_time "time")
    field: (field_identifier) @_sleep (#eq? @_sleep "Sleep"))
  arguments: (argument_list . (_) @_d .)
  (#not-match? @_d "^0$")) @sleep
"#;

/// go-snaps, cupaloy and autogold.
const SNAPSHOTS: &str = r#"
(call_expression
  function: (selector_expression
    operand: (identifier) @_lib
    field: (field_identifier) @_m)
  (#any-of? @_lib "snaps" "cupaloy" "autogold")
  (#match? @_m "^(Match\\w*Snapshot\\w*|Snapshot\\w*|Expect\\w*)$")) @snapshot
"#;

/// `if _, err := os.Stat(p); os.IsNotExist(err)`, in the `if`'s initializer;
/// `err != nil` and a failed read say the same of a golden file.
const MISSING: &str = r#"
(if_statement
  initializer: (short_var_declaration
    right: (expression_list
      (call_expression
        function: (selector_expression operand: (identifier) @_os field: (field_identifier) @_stat)
        arguments: (argument_list . (_) @path))))
  condition: (_) @_cond
  (#eq? @_os "os")
  (#any-of? @_stat "Stat" "Lstat" "ReadFile" "Open")
  (#match? @_cond "^(os\\.IsNotExist\\(\\w+\\)|errors\\.Is\\(\\w+, *(os|fs)\\.ErrNotExist\\)|\\w+ *!= *nil)$"))
"#;

/// `os.WriteFile`, `ioutil.WriteFile`, `os.Create`, and `os.OpenFile` for writing.
const WRITE: &str = r#"
(call_expression
  function: (selector_expression operand: (identifier) @_os field: (field_identifier) @_w)
  (#any-of? @_os "os" "ioutil")
  (#any-of? @_w "WriteFile" "Create")) @write
(call_expression
  function: (selector_expression operand: (identifier) @_os field: (field_identifier) @_w)
  arguments: (argument_list . (_) . (_) @_flags)
  (#eq? @_os "os") (#eq? @_w "OpenFile")
  (#match? @_flags "O_(WRONLY|RDWR|CREATE|APPEND)")) @write
"#;

/// Every call, and every composite literal and `new(…)`, which make a
/// testify mock (`&MockStore{}`, `new(MockStore)`): their whole text is the
/// callee, so a helper `mockServer()` called bare is not mistaken for one.
const CALLS: &str = r#"
(call_expression function: (_) @callee arguments: (argument_list) @args)
(composite_literal body: (literal_value) @args) @callee
(call_expression function: (identifier) @_new (#eq? @_new "new") arguments: (argument_list) @args) @callee
"#;

/// gomock's generated `NewMockStore(ctrl)`, mockery's `mocks.NewStore(t)`,
/// and a testify mock made by literal or `new`, named as one (`MockStore`,
/// `mockStore`, `StoreMock`, `mocks.Store`). Not `gomock.NewController`:
/// a controller replaces nothing.
const MOCKS: &str = r"^(?:\w+\.)?NewMock\w*$|^mocks\.New\w+$|^(?:new\()?(?:mocks\.\w+|(?:\w+\.)?(?:Mock[A-Z0-9_]\w*|mock[A-Z]\w*|\w+Mock))(?:\{|\)$)";

/// An expectation on a mock, or an assertion on what it recorded (`m.Calls`).
const ON_MOCK: &str = r"\.EXPECT\(\)\.|(?:^|\.)(?:AssertExpectations|AssertCalled|AssertNotCalled|AssertNumberOfCalls|AssertExpectationsForObjects)\(|^(?:assert|require)\.\w+\(.*\.Calls\b";

/// What a file imports. A Go mock names no module, so this only finds what a
/// test file is named after; nothing it mocks is ever matched against it.
const BINDINGS: &str = r#"
(import_spec name: (package_identifier)? @bound path: (interpreted_string_literal (interpreted_string_literal_content) @module))
"#;

/// Nothing puts a Go mock back: it was passed in, not patched over.
/// `ctrl.Finish()` checks the expectations; it restores nothing.
const RESTORES: &str = r"^$";

/// `testing/quick`'s `&quick.Config{MaxCount: 10}`.
const RUNS: &str = r#"
(composite_literal
  type: (qualified_type package: (package_identifier) @_q (#eq? @_q "quick") name: (type_identifier) @_c (#eq? @_c "Config"))
  body: (literal_value
    (keyed_element
      key: (literal_element (identifier) @name (#eq? @name "MaxCount"))
      value: (literal_element (int_literal) @runs))))
"#;

fn definition<'t>(node: Node<'t>, text: &str) -> Option<Test<'t>> {
    if node.kind() != "function_declaration" || node.parent().is_none_or(|p| p.kind() != "source_file") {
        return None;
    }
    let name = text_of(&node.child_by_field_name("name")?, text);
    let kind = ["Test", "Fuzz"].into_iter().find(|k| runs_as(name, k))?;
    // `go test` runs `TestX(t *testing.T)` and `FuzzX(f *testing.F)`; a
    // helper named `TestdataPath()` or `TestMain(m *testing.M)` is not one.
    let want = if kind == "Test" { "*testing.T" } else { "*testing.F" };
    let params = node.child_by_field_name("parameters")?;
    let mut cursor = params.walk();
    let declared: Vec<Node> = params.named_children(&mut cursor).collect();
    let [param] = declared[..] else { return None };
    let ty = param.child_by_field_name("type").map(|t| text_of(&t, text).split_whitespace().collect::<String>());
    if ty.as_deref() != Some(want) {
        return None;
    }
    let body = node.child_by_field_name("body");
    let table = body.is_some_and(|b| table_driven(b, text));
    Some(Test { node, name: Some(name.to_owned()), body, table })
}

/// `Test`, or `Test` and a name that does not start with a lower-case letter.
fn runs_as(name: &str, prefix: &str) -> bool {
    name.strip_prefix(prefix).is_some_and(|rest| !rest.starts_with(|c: char| c.is_lowercase()))
}

/// A `t.Run(…)` inside a `for … range`: one subtest per row.
fn table_driven(body: Node, text: &str) -> bool {
    let mut cursor = body.walk();
    let mut stack = vec![body];
    while let Some(n) = stack.pop() {
        if n.kind() == "call_expression" && in_range_loop(n, body) {
            let callee = n.child_by_field_name("function").map_or("", |f| text_of(&f, text));
            if callee.ends_with(".Run") {
                return true;
            }
        }
        stack.extend(n.named_children(&mut cursor));
    }
    false
}

fn in_range_loop(node: Node, within: Node) -> bool {
    let mut at = node.parent();
    while let Some(n) = at.filter(|n| n.id() != within.id()) {
        let mut cursor = n.walk();
        if n.kind() == "for_statement" && n.named_children(&mut cursor).any(|c| c.kind() == "range_clause") {
            return true;
        }
        at = n.parent();
    }
    false
}
