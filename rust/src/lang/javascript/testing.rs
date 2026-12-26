//! The `testing` capability for JavaScript and TypeScript (see ../testing.rs).
use tree_sitter::Node;

use crate::lang::testing::{Asserts, Golden, Hollow, Mocks, Spies, Test, Testing};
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
        member: MEMBER,
        spies: Some(&Spies { callee: SPIES, replaces: REPLACES }),
        wraps: None,
        restores: RESTORES,
    }),
    runs: Some(RUNS),
    hollow: Some(&Hollow {
        always: None,
        names: &[caught::NAMES, unawaited::NAMES],
        caught: caught::caught,
        on_error: on_error::on_error,
        unawaited: Some(unawaited::unawaited),
        adrift: Some(adrift::adrift),
        unfinished: Some(unfinished::unfinished),
        replaced: None,
    }),
});

/// Calls, and `.should` chains, which assert without a call of their own.
/// So does what a fast-check property's predicate returns, under
/// `fc.assert`: the run fails when it is `false`. A block-bodied predicate
/// asserts through its `return`s; one with none asserts only through the
/// calls in it. `fc.check` reports and never fails, so it is not read.
const ASSERTS: &str = r#"
(call_expression function: (_) @callee) @call
(member_expression property: (property_identifier) @_should (#eq? @_should "should")) @assert
(call_expression
  function: (member_expression property: (property_identifier) @_assert (#eq? @_assert "assert"))
  arguments: (arguments . (call_expression
    function: [
      (identifier) @_property
      (member_expression property: (property_identifier) @_property)
    ] (#any-of? @_property "property" "asyncProperty")
    arguments: (arguments [
      (arrow_function body: (expression) @assert)
      (arrow_function body: (statement_block [
        (return_statement (_)) @assert
        (if_statement consequence: [
          (return_statement (_)) @assert
          (statement_block (return_statement (_)) @assert)
        ])
      ]))
      (function_expression body: (statement_block [
        (return_statement (_)) @assert
        (if_statement consequence: [
          (return_statement (_)) @assert
          (statement_block (return_statement (_)) @assert)
        ])
      ]))
    ] .))))
"#;

const CALLEE: &str = r"^(?:expect|assert|should)(?:\.\w+)*$|^t\.(?:equal|deepEqual|strictEqual|ok|is|not|true|false|throws|rejects|match|like|same|assert)\w*(?:\.\w+)*$|^sinon\.assert(?:\.\w+)*$";

const TRIVIAL: &str = r"^expect\(.*\) ?\. ?(?:toBeDefined|toBeTruthy|toBeInstanceOf)\( ?[\w.$]* ?\)$|^expect\( ?true ?\)|^assert(?:\.ok)?\( ?true ?\)$|^true$";

const EQUALITY: &str = r#"
(call_expression
  function: (member_expression
    object: (identifier) @_assert (#eq? @_assert "assert")
    property: (property_identifier) @_eq (#any-of? @_eq "equal" "strictEqual" "deepEqual" "deepStrictEqual"))
  arguments: (arguments . (_) @left . (_) @right)) @assert
(call_expression
  function: (member_expression
    object: (call_expression
      function: (identifier) @_expect (#eq? @_expect "expect")
      arguments: (arguments . (_) @left))
    property: (property_identifier) @_eq (#any-of? @_eq "toBe" "toEqual" "toStrictEqual"))
  arguments: (arguments . (_) @right)) @assert
"#;

const MISSING: &str = r#"
(unary_expression
  operator: "!"
  argument: (call_expression
    function: [
      (identifier) @_exists
      (member_expression property: (property_identifier) @_exists)
    ] (#eq? @_exists "existsSync")
    arguments: (arguments . (_) @path)))
"#;

const WRITE: &str = r#"
(call_expression
  function: [
    (identifier) @_write
    (member_expression property: (property_identifier) @_write)
  ] (#any-of? @_write "writeFile" "writeFileSync")) @write
"#;

/// fast-check's `numRuns`, in `fc.assert`'s parameters or `fc.configureGlobal`.
const RUNS: &str = r#"
(pair
  key: [
    (property_identifier) @name
    (string (string_fragment) @name)
  ] (#eq? @name "numRuns")
  value: (number) @runs)
"#;

/// A zero wait yields a turn of the event loop; it is not a sleep.
const SLEEPS: &str = r#"
(new_expression
  constructor: (identifier) @_promise (#eq? @_promise "Promise")
  arguments: (arguments .
    (arrow_function
      [
        parameters: (formal_parameters . (_) @_resolve .)
        parameter: (identifier) @_resolve
      ]
      body: (call_expression
        function: (identifier) @_timeout (#eq? @_timeout "setTimeout")
        arguments: (arguments . (identifier) @_called . [(number) (identifier) (member_expression)] @_ms .)))
    .)
  (#eq? @_resolve @_called)
  (#not-match? @_ms "^[0_.]+$")) @sleep
(call_expression
  function: [
    (identifier) @_sleep
    (member_expression property: (property_identifier) @_sleep @from)
  ] (#any-of? @_sleep "waitForTimeout" "sleep" "delay")
  arguments: (arguments . [(number) (identifier) (member_expression)] @_ms .)
  (#not-match? @_ms "^[0_.]+$")) @sleep
(await_expression
  (call_expression
    function: (identifier) @_timeout (#eq? @_timeout "setTimeout")
    arguments: (arguments . [(number) (identifier) (member_expression)] @_ms)
    (#not-match? @_ms "^[0_.]+$")) @sleep)
"#;

/// What may sit between `it`/`test` and its arguments: `test.only(…)`,
/// `it.concurrent.each(table)(…)`. A `describe` groups tests; it is not one.
const MODIFIERS: &[&str] = &["concurrent", "serial", "failing", "skip", "only", "todo"];
const HEADS: &[&str] = &["it", "test"];
/// A test that does not run has nothing to judge, but is still counted: a
/// skipped test is `escape-hatches`' to report.
const IDLE: &[&str] = &["skip", "todo"];

const CALLS: &str = "(call_expression function: (_) @callee arguments: (arguments) @args)";

/// Vitest's and Jest's module mocks, spies and stand-ins, and sinon's. Not
/// `vi.mocked(x)`, which only types `x` as the mock it already is, nor
/// `vi.stubEnv`, which sets the environment.
const MOCKS: &str = r"^(?:vi|jest)\.(?:mock|doMock|unstable_mockModule|spyOn|fn|stubGlobal|replaceProperty)$|^sinon\.(?:stub|spy|mock|fake|replace\w*|createStubInstance)$";

/// A matcher about calls, or a sinon assertion, or what a spy recorded.
const ON_MOCK: &str = r"^expect\(.*\) ?\. ?(?:not ?\. ?)?(?:toHaveBeenCalled\w*|toBeCalled\w*|toHaveBeenLastCalledWith|toHaveBeenNthCalledWith|lastCalledWith|nthCalledWith|toHaveReturned\w*|toReturn\w*)\(|^sinon\.assert\.|^expect\( ?[\w$.]+\.(?:mock\.(?:calls|results|lastCall)|callCount|called\w*|notCalled)\b";

const BINDINGS: &str = r#"
(import_statement (import_clause (identifier) @bound) source: (string (string_fragment) @module))
(import_statement (import_clause (namespace_import (identifier) @bound)) source: (string (string_fragment) @module))
(import_statement
  (import_clause (named_imports (import_specifier name: (_) @name alias: (_)? @bound)))
  source: (string (string_fragment) @module))
(variable_declarator
  name: (identifier) @bound
  value: (call_expression
    function: (identifier) @_require (#eq? @_require "require")
    arguments: (arguments . (string (string_fragment) @module))))
(variable_declarator
  name: (object_pattern (shorthand_property_identifier_pattern) @name)
  value: (call_expression
    function: (identifier) @_require (#eq? @_require "require")
    arguments: (arguments . (string (string_fragment) @module))))
"#;

/// `vi.mock("./db")` replaces the whole module.
const MEMBER: Option<char> = None;

/// Vitest's, Jest's and sinon's restore of every spy and stub so far.
const RESTORES: &str = r"^(?:vi|jest)\.(?:restoreAllMocks|unstubAllGlobals)$|^sinon\.restore$";

/// A spy calls the real function until a `mock…` method, or sinon's
/// `returns` and `callsFake`, tells it otherwise.
const SPIES: &str = r"^(?:vi|jest)\.spyOn$|^sinon\.spy$";

const REPLACES: &str = r"^(?:mockImplementation|mockImplementationOnce|mockReturnValue|mockReturnValueOnce|mockResolvedValue|mockResolvedValueOnce|mockRejectedValue|mockRejectedValueOnce|returns|resolves|rejects|callsFake|throws)$";

fn definition<'t>(node: Node<'t>, text: &str) -> Option<Test<'t>> {
    if node.kind() != "call_expression" {
        return None;
    }
    let args = node.child_by_field_name("arguments").filter(|a| a.kind() == "arguments")?;
    let callee = node.child_by_field_name("function")?;
    // `test.each(table)` is the table, not the test: the test is the call it returns.
    if callee.kind() == "member_expression" && property(&callee, text) == Some("each") {
        return None;
    }
    let (idle, table) = head(callee, text)?;
    let mut cursor = args.walk();
    let named: Vec<Node> = args.named_children(&mut cursor).collect();
    let name = named
        .first()
        .filter(|n| matches!(n.kind(), "string" | "template_string"))
        .map(|n| unquote(text_of(n, text)).to_owned());
    let body = named
        .iter()
        .filter(|n| matches!(n.kind(), "arrow_function" | "function_expression"))
        .find_map(|f| f.child_by_field_name("body"))
        .filter(|_| !idle);
    Some(Test { node, name, body, table })
}

/// Whether `callee` is a test function: whether it is one that does not run,
/// and whether it runs once per row of an `.each` table.
fn head(callee: Node, text: &str) -> Option<(bool, bool)> {
    let mut at = callee;
    let mut idle = false;
    let mut table = false;
    loop {
        match at.kind() {
            "identifier" => return HEADS.contains(&text_of(&at, text)).then_some((idle, table)),
            "member_expression" => {
                let p = property(&at, text)?;
                if !MODIFIERS.contains(&p) {
                    return None;
                }
                idle |= IDLE.contains(&p);
                at = at.child_by_field_name("object")?;
            }
            // `.each(table)` or `.each`…``: the table, then the test.
            "call_expression" => {
                at = at.child_by_field_name("function").filter(|f| property(f, text) == Some("each"))?;
                at = at.child_by_field_name("object")?;
                table = true;
            }
            _ => return None,
        }
    }
}

/// A string literal's content: every quote here is one byte.
fn unquote(literal: &str) -> &str {
    literal.get(1..literal.len().saturating_sub(1)).unwrap_or_default()
}

fn property<'s>(member: &Node, text: &'s str) -> Option<&'s str> {
    member.child_by_field_name("property").map(|p| text_of(&p, text))
}

/// Jest's and Vitest's snapshot matchers, inline or not.
const SNAPSHOTS: &str = r#"
(call_expression
  function: (member_expression
    property: (property_identifier) @_m
    (#match? @_m "^(?:toMatch|toThrowErrorMatching)(?:Inline)?Snapshot$|^toMatchFileSnapshot$"))) @snapshot
"#;

mod adrift;
mod caught;
mod on_error;
#[cfg(test)]
mod tests;
mod unawaited;
mod unfinished;
