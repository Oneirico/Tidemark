//! The `testing` capability (see caps.rs): what a test is, what it asserts,
//! and the shapes of a test that cannot fail (`test-count`, `test-assertions`,
//! `test-sleeps`, `test-tautology`, `test-mirror`, `test-mocks`, `property-runs`). Read from the tree, so a test named in a
//! comment or a string is not a test.
use std::collections::HashSet;

use tree_sitter::{Node, Tree};

use super::Pack;

/// One test definition.
#[derive(Clone, Debug)]
pub struct Test<'t> {
    /// The node that defines it: the `it(…)` call, the `def`, the `@test`.
    pub node: Node<'t>,
    /// What the test is called, when its definition names it: the string's
    /// content, without its quotes.
    pub name: Option<String>,
    /// What runs, when the definition has a body to judge: a `.todo` or a
    /// skipped test has none, and a Julia `@test` is an assertion, not a body.
    pub body: Option<Node<'t>>,
    /// Whether it runs once per row of a table its definition holds
    /// (pytest's `parametrize`, `test.each`, `#[test_case]`): already one
    /// table-driven test, whatever another's body.
    pub table: bool,
}

/// What is an assertion inside a test's body.
pub struct Asserts {
    /// Every call (`@call`, what it calls as `@callee`) and every node that
    /// asserts by itself (`@assert`: Python's `assert`, a `.should` chain).
    pub query: &'static str,
    /// A callee, as written with whitespace removed, that asserts.
    pub callee: &'static str,
    /// An assertion, whitespace collapsed to single spaces, that cannot fail
    /// usefully (`expect(x).toBeDefined()`, `assert True`).
    pub trivial: &'static str,
}

/// What replaces real code with a stand-in (`test-mocks`, #84).
pub struct Mocks {
    /// Every call, what it calls as `@callee` and its arguments as `@args`.
    pub calls: &'static str,
    /// A callee, as written with whitespace removed, that mocks: patches a
    /// target (`vi.mock("./db")`, `patch("app.db.connect")`,
    /// `monkeypatch.setattr(obj, "name", …)`) or makes a stand-in (`vi.fn()`,
    /// `MagicMock()`). The arguments say which.
    pub callee: &'static str,
    /// An assertion, whitespace collapsed to single spaces, about a mock
    /// rather than about what the code did: `expect(fn).toHaveBeenCalled()`,
    /// `m.assert_called_once_with(…)`, `assert m.called`.
    pub on_mock: &'static str,
    /// What a file binds from each module it imports: `@module` as written,
    /// the name taken from it as `@name`, the local name as `@bound`. A match
    /// without `@name` binds the module itself — to `@bound`, or to the
    /// module's own text (Python's `import app.db`).
    pub bindings: &'static str,
    /// The separator after which a string target names a member of a module
    /// (Python's `app.db.connect`); None where a string target is a module.
    pub member: Option<char>,
    /// Mocks that call the real function until told otherwise; None where
    /// every mock replaces what it names.
    pub spies: Option<&'static Spies>,
    /// Arguments, whitespace removed, that make a mock call through to what
    /// it replaces (Python's `wraps=`).
    pub wraps: Option<&'static str>,
    /// A callee that puts back everything mocked so far
    /// (`monkeypatch.undo()`, `vi.restoreAllMocks()`).
    pub restores: &'static str,
}

pub struct Spies {
    /// A callee that watches what it is given (`vi.spyOn(orders, "place")`).
    pub callee: &'static str,
    /// A method of the spy that makes it stand in instead (`.mockReturnValue(…)`).
    pub replaces: &'static str,
}

/// `Hollow::unawaited`: the assertion, the file's text and its `names`.
pub type Unawaited = fn(Node, &str, &HashSet<&str>) -> bool;

/// The shapes of a test that cannot fail that only the language's own rules
/// tell from one that can (#168).
pub struct Hollow {
    /// None for a language where no condition is judged.
    pub always: Option<&'static Always>,
    /// The names, as `@name`, that show what a file's assertions are where
    /// that decides whether they throw or are waited for.
    pub names: &'static [&'static str],
    /// Whether nothing in a test's body can fail it, given the assertions in
    /// it and the file's `names`: a `try` around each swallows its failure.
    pub caught: fn(Node, &[Node], &str, &HashSet<&str>) -> bool,
    /// Whether a test's assertions, all of them, run only when something is
    /// thrown, and nothing else fails it (#223).
    pub on_error: fn(Node, &[Node], &str) -> bool,
    /// Whether an assertion, as its whole chain, is a promise nothing waits
    /// for, given the file's `names` (#213). None where none is a promise.
    pub unawaited: Option<Unawaited>,
    /// What finds the calls of a file's own async functions that nothing waits
    /// for (#225): a call that is a statement (`@call`, what it calls as
    /// `@name`), one given what ends the test (`@told`), the name of an async
    /// function (`@async`), every name the file binds (`@bound`), and one that
    /// is not to be judged (`@other`). None where no function is async.
    pub adrift: Option<&'static str>,
    /// The file's assertions, by the id of their whole chain, that are written
    /// and never made (#219). None where such a statement is not read.
    pub unfinished: Option<fn(&Tree, &str) -> HashSet<usize>>,
    /// The file's functions, by node id, whose place a later one of the same
    /// name takes, so that a test among them never runs. None where a test is
    /// not defined by its name.
    pub replaced: Option<fn(&Tree, &str) -> HashSet<usize>>,
}

/// Conditions that hold whatever the code does.
pub struct Always {
    /// An assertion that something is true, as `@assert`, and what, as `@condition`.
    pub conditions: &'static str,
    /// Where a file gives a builtin that `holds` relies on (Python's `len`)
    /// a meaning of its own.
    pub rebinds: &'static str,
    /// A condition that holds whatever the code does (`x == 2 or True`),
    /// without the parentheses around it; None for one that may not. The last
    /// argument says that the file has no `rebinds`.
    pub holds: for<'t> fn(Node<'t>, &str, bool) -> Option<Node<'t>>,
}

/// A test that writes its expected file when the file is missing.
pub struct Golden {
    /// A check that a file is missing, its path expression as `@path`.
    pub missing: &'static str,
    /// A call that writes a file, as `@write`.
    pub write: &'static str,
}

pub struct Testing {
    /// The test `node` defines, if it is one. Called on every node of the tree.
    pub definition: for<'t> fn(Node<'t>, &str) -> Option<Test<'t>>,
    /// None where the tests are the assertions (Julia).
    pub asserts: Option<&'static Asserts>,
    /// An equality assertion (`@assert`) and its two sides (`@left`, `@right`).
    pub equality: &'static str,
    pub golden: Golden,
    /// A fixed wait, as `@sleep`; its key starts at `@from` when captured.
    pub sleeps: &'static str,
    /// A snapshot assertion, as `@snapshot`: what the code printed last time,
    /// written by the tool, inline or in a file beside the test.
    pub snapshots: &'static str,
    /// None for a language whose tests do not mock by call (Rust, Julia).
    pub mocks: Option<&'static Mocks>,
    /// A property-test library's run count written as a number, as `@runs`,
    /// with the setting's name as `@name` (`numRuns`, `max_examples`,
    /// `with_cases`). None where no library is read (Julia).
    pub runs: Option<&'static str>,
    /// None for a language where these shapes are not read.
    pub hollow: Option<&'static Hollow>,
}

/// Every test in `tree`, in source order.
pub fn tests_of<'t>(pack: &Pack, tree: &'t Tree, text: &str) -> Vec<Test<'t>> {
    let Some(cap) = pack.caps.testing else { return Vec::new() };
    let mut out = Vec::new();
    let mut cursor = tree.walk();
    loop {
        if let Some(t) = (cap.definition)(cursor.node(), text) {
            out.push(t);
        }
        if cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return out;
            }
        }
    }
}

/// The whole chain a call or member access is the head of: from `expect(x)`
/// to `expect(x).not.toBe(y)`. Every grammar here names a call's callee
/// `function`, and a member access's receiver `object`, or `operand` (Go).
pub fn chain_of(node: Node) -> Node {
    let mut at = node;
    while let Some(parent) = at.parent() {
        let holds = |field| parent.child_by_field_name(field).is_some_and(|c| c.id() == at.id());
        if !(holds("function") || holds("object") || holds("operand")) {
            break;
        }
        at = parent;
    }
    at
}

/// Whether `inner` lies within `outer`.
pub fn within(inner: &Node, outer: &Node) -> bool {
    outer.start_byte() <= inner.start_byte() && inner.end_byte() <= outer.end_byte()
}

/// The `if` whose condition holds `check`, and whose branch (not its `else`)
/// holds `write`. Every grammar here names these `condition` and `alternative`;
/// Go's `if` may check in its `initializer` (`if _, err := os.Stat(p); …`).
pub fn guarded_write(check: &Node, write: &Node) -> bool {
    let mut at = *check;
    while let Some(parent) = at.parent() {
        let guard: Vec<Node> =
            ["condition", "initializer"].into_iter().filter_map(|f| parent.child_by_field_name(f)).collect();
        if guard.iter().any(|g| within(check, g)) {
            let in_else = parent.child_by_field_name("alternative").is_some_and(|e| within(write, &e));
            return within(write, &parent) && !guard.iter().any(|g| within(write, g)) && !in_else;
        }
        at = parent;
    }
    false
}

#[cfg(test)]
mod tests;
