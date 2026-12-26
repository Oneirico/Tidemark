//! The `testing` capability for Python (see ../testing.rs).
use tree_sitter::Node;

use crate::lang::testing::{Always, Asserts, Golden, Hollow, Mocks, Test, Testing};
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
        spies: None,
        wraps: WRAPS,
        restores: RESTORES,
    }),
    runs: Some(RUNS),
    hollow: Some(&Hollow {
        always: Some(&Always { conditions: always::CONDITIONS, rebinds: always::REBINDS, holds: always::always }),
        names: &[],
        caught: caught::caught,
        on_error: on_error::on_error,
        unawaited: None,
        adrift: Some(adrift::ADRIFT),
        unfinished: None,
        replaced: Some(replaced::replaced),
    }),
});

const ASSERTS: &str = r"
(call function: (_) @callee) @call
(assert_statement) @assert
";

/// pytest's context managers, unittest's methods, a mock's `assert_called…`,
/// and the `assert_…` functions of numpy and pandas, imported bare or not.
const CALLEE: &str = r"^pytest\.(?:raises|warns|fail)$|^self\.(?:assert\w*|fail)$|(?:^|\.)assert_\w+$";

const TRIVIAL: &str = r"^assert True(?: ?,.*)?$|^self\.assertTrue\( ?True ?\)$";

const EQUALITY: &str = r#"
(assert_statement . (comparison_operator . (_) @left . "==" . (_) @right .)) @assert
(call
  function: (attribute
    object: (identifier) @_self (#eq? @_self "self")
    attribute: (identifier) @_eq (#any-of? @_eq "assertEqual" "assertEquals"))
  arguments: (argument_list . (_) @left . (_) @right)) @assert
"#;

/// `not path.exists()`, `not os.path.exists(path)`.
const MISSING: &str = r#"
(not_operator
  argument: (call
    function: (attribute object: (_) @path attribute: (identifier) @_exists (#any-of? @_exists "exists" "is_file"))
    arguments: (argument_list) @_none (#eq? @_none "()")))
(not_operator
  argument: (call
    function: (attribute
      object: (attribute object: (identifier) @_os attribute: (identifier) @_path)
      attribute: (identifier) @_exists)
    arguments: (argument_list . (_) @path .))
  (#eq? @_os "os") (#eq? @_path "path") (#any-of? @_exists "exists" "isfile"))
"#;

/// Writing or appending: `.write_text(…)`, `json.dump(…)`, `open(p, "w")`.
const WRITE: &str = r#"
(call
  function: (attribute attribute: (identifier) @_write (#any-of? @_write "write_text" "write_bytes"))) @write
(call
  function: (attribute object: (identifier) @_json attribute: (identifier) @_dump)
  (#eq? @_json "json") (#eq? @_dump "dump")) @write
(call
  function: (identifier) @_open (#eq? @_open "open")
  arguments: (argument_list . (_) . (string) @_mode (#match? @_mode "^[rRbBuUfF]*['\"][wa]"))) @write
(call
  function: (attribute attribute: (identifier) @_open (#eq? @_open "open"))
  arguments: (argument_list . (string) @_mode (#match? @_mode "^[rRbBuUfF]*['\"][wa]"))) @write
(call
  function: [(identifier) (attribute attribute: (identifier))] @_open
  arguments: (argument_list
    (keyword_argument
      name: (identifier) @_kw (#eq? @_kw "mode")
      value: (string) @_mode (#match? @_mode "^[rRbBuUfF]*['\"][wa]")))
  (#match? @_open "(^|\\.)open$")) @write
"#;

/// A zero wait yields a turn of the event loop; it is not a sleep.
const SLEEPS: &str = r#"
(call
  function: [
    (identifier) @_sleep
    (attribute attribute: (identifier) @_sleep)
  ] (#eq? @_sleep "sleep")
  arguments: (argument_list . [(integer) (float) (identifier) (attribute)] @_s .)
  (#not-match? @_s "^[0_.]+$")) @sleep
"#;

const CALLS: &str = "(call function: (_) @callee arguments: (argument_list) @args)";

/// `unittest.mock`'s patches and stand-ins, pytest-mock's `mocker`, and
/// `monkeypatch.setattr`. A bare `x.patch(…)` is not one: a test client's
/// `client.patch("/orders/1")` sends an HTTP PATCH.
const MOCKS: &str = r"^(?:(?:unittest\.)?mock\.|mocker\.)?patch(?:\.object|\.dict|\.multiple)?$|^monkeypatch\.setattr$|^(?:(?:unittest\.)?mock\.|mocker\.)?(?:Mock|MagicMock|AsyncMock|NonCallableMock|NonCallableMagicMock|PropertyMock|create_autospec)$";

/// A mock's own `assert_called…` methods, and assertions on what it recorded.
const ON_MOCK: &str = r"(?:^|\.)assert_(?:called\w*|not_called|any_call|has_calls|awaited\w*|not_awaited|any_await|has_awaits)\(|^(?:assert |self\.assert\w*\().*\.(?:called|call_count|call_args|call_args_list|mock_calls|method_calls|await_count|await_args|await_args_list)\b";

const BINDINGS: &str = r"
(import_statement name: (dotted_name) @module)
(import_statement name: (aliased_import name: (dotted_name) @module alias: (identifier) @bound))
(import_from_statement module_name: (_) @module name: (dotted_name) @name)
(import_from_statement
  module_name: (_) @module
  name: (aliased_import name: (dotted_name) @name alias: (identifier) @bound))
";

/// `patch("app.db.connect")` replaces `connect` in `app.db`.
const MEMBER: Option<char> = Some('.');

/// pytest's and pytest-mock's undo, and `unittest.mock`'s.
const RESTORES: &str = r"^monkeypatch\.undo$|^mocker\.stopall$|^(?:(?:unittest\.)?mock\.)?patch\.stopall$";

/// `patch.object(orders, "place", wraps=orders.place)` records, and calls the real one.
const WRAPS: Option<&str> = Some(r"(?:^|[(,])wraps=");

fn definition<'t>(node: Node<'t>, text: &str) -> Option<Test<'t>> {
    if node.kind() != "function_definition" {
        return None;
    }
    let name = text_of(&node.child_by_field_name("name")?, text);
    if !name.starts_with("test") {
        return None;
    }
    // pytest and unittest collect a module's functions and a class's methods,
    // not a function nested in another.
    let mut holder = node.parent()?;
    if holder.kind() == "decorated_definition" {
        holder = holder.parent()?;
    }
    let collected = match holder.kind() {
        "module" => true,
        "block" => holder.parent().is_some_and(|c| c.kind() == "class_definition"),
        _ => false,
    };
    let body = node.child_by_field_name("body");
    collected.then(|| Test { node, name: Some(name.to_owned()), body, table: parametrized(node, text) })
}

/// `@pytest.mark.parametrize(…)`, however `pytest` was imported.
fn parametrized(node: Node, text: &str) -> bool {
    let Some(decorated) = node.parent().filter(|p| p.kind() == "decorated_definition") else { return false };
    let mut cursor = decorated.walk();
    decorated.named_children(&mut cursor).filter(|d| d.kind() == "decorator").any(|d| {
        let called = d.named_child(0).map(|e| e.child_by_field_name("function").unwrap_or(e));
        called.is_some_and(|c| text_of(&c, text).rsplit('.').next() == Some("parametrize"))
    })
}

/// Hypothesis's `max_examples`, given to `settings(…)` as a decorator or a
/// value. Not `settings.register_profile(…)`: a profile is chosen by its name
/// where the suite runs, which is how CI sets its own count.
const RUNS: &str = r#"
(call
  function: [
    (identifier) @_settings
    (attribute attribute: (identifier) @_settings)
  ] (#eq? @_settings "settings")
  arguments: (argument_list
    (keyword_argument name: (identifier) @name (#eq? @name "max_examples") value: (integer) @runs)))
"#;

/// syrupy's and inline-snapshot's `== snapshot` / `== snapshot(…)`, and
/// pytest-snapshot's `snapshot.assert_match(…)`.
const SNAPSHOTS: &str = r#"
(assert_statement
  (comparison_operator
    [(identifier) @_s (call function: (identifier) @_s)]
    (#eq? @_s "snapshot"))) @snapshot
(call
  function: (attribute
    object: (identifier) @_s (#eq? @_s "snapshot")
    attribute: (identifier) @_m (#any-of? @_m "assert_match" "assert_match_dir"))) @snapshot
"#;

mod adrift;
mod always;
mod caught;
mod on_error;
mod replaced;
#[cfg(test)]
mod tests;
