//! The `gates` capability (see caps.rs): what a test file reaches outside its
//! tests for — environment variables that skip its tests (`dark-tests`),
//! source files it reads as text (`source-pins`), the modules it imports
//! (`test-only-code`). A pack answers per node; the checks hold the logic, so
//! each language says only what its syntax is.
use tree_sitter::{Node, Tree};

use super::Pack;
use super::mounts::Manifest;
use super::query::text_of;

pub struct Gates {
    /// What `node` is, read as a value (see `Value`).
    pub value: for<'t, 's> fn(Node<'t>, &'s str) -> Value<'t, 's>,
    /// The value of a string literal with nothing interpolated into it.
    pub string: fn(Node, &str) -> Option<String>,
    /// What a call calls, if `node` is a call.
    pub callee: for<'t, 's> fn(Node<'t>, &'s str) -> Option<Callee<'s>>,
    /// `name = value`: captures `@name` and `@value`.
    pub assignments: &'static str,
    /// The node kinds an assignment may sit inside and still bind a name at
    /// the top of its module, where another module can import it.
    pub top: &'static [&'static str],
    pub skips: Option<&'static Skips>,
    pub reads: Option<&'static Reads>,
    pub imports: Option<&'static Imports>,
}

/// Tests skipped by a condition (`dark-tests`).
pub struct Skips {
    /// Each condition that skips tests: captures `@cond`.
    pub sites: &'static str,
    /// Whether the tests under the condition run when it holds (Julia's
    /// `if haskey(ENV, …)`), rather than being skipped.
    pub runs_when_set: bool,
    /// How many tests the gate whose condition is `cond` holds back.
    pub held: fn(Node, &str) -> usize,
}

/// Files read as text and asserted on (`source-pins`).
pub struct Reads {
    /// Whether a call reads a file's text.
    pub read: fn(&Callee) -> bool,
    /// Whether `node` is a whole assertion: `expect(a).not.toBe(b)`, not the
    /// `expect(a)` inside it.
    pub assertion: fn(Node, &str) -> bool,
    /// Whether an assertion bans rather than requires: it fails when the
    /// text appears, which is the property it claims, so it is no pin.
    pub negated: fn(Node, &str) -> bool,
    /// `for name in over`: captures `@name` and `@over`.
    pub loops: &'static str,
}

/// What a file imports (`test-only-code`, and `dark-tests` across test modules).
pub struct Imports {
    /// Captures `@module` as written, and per name imported from it `@name`
    /// (with `@alias` when it is bound under another).
    pub query: &'static str,
    /// The repository path (no extension) a relative module names from the
    /// file at the second argument; `None` when it is not relative.
    pub relative: fn(&str, &str) -> Option<String>,
    /// The path a non-relative module ends with: `@/lib/x` → `lib/x`, `a.b` → `a/b`.
    pub tail: fn(&str) -> String,
    /// The module a name imported from a module would be, if it named one
    /// (`from pkg import mod`).
    pub submodule: Option<fn(&str, &str) -> String>,
    /// The file that stands for its directory: `index`, `__init__`.
    pub index: &'static str,
    /// Set where an import names a folder rather than a file (Go's package).
    pub folders: Option<&'static Folders>,
}

/// A language whose import names a folder, every file in it one module, by
/// a path only its manifest maps onto the repository (`go.mod`).
pub struct Folders {
    /// Where the repository's own imports land: an import no mount answers
    /// is another repository's.
    pub manifest: &'static Manifest,
    /// Whether only the repository can import the folder at this path (Go's
    /// `internal/`). Any other may be a library's API, imported where no
    /// file here shows, so it is never judged.
    pub private: fn(&str) -> bool,
}

/// A callee: its last name, and whether that name is reached through
/// something (`fs.readFileSync`, `self.assertIn`) or stands alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Callee<'s> {
    pub name: &'s str,
    pub qualified: bool,
}

/// A node read as a value: as much as the checks need to know whether an
/// environment variable's absence makes a condition hold, and what text a
/// name holds.
#[derive(Clone, Copy, Debug)]
pub enum Value<'t, 's> {
    /// Reads the variable: absent (falsy) when it is unset.
    Env(&'s str),
    /// Holds exactly when the variable is unset: `"X" not in os.environ`.
    Unset(&'s str),
    /// A local name.
    Name(&'s str),
    /// A name another module binds, reached without importing it by name:
    /// `__import__("m").NAME`.
    Imported {
        module: &'s str,
        name: &'s str,
    },
    Not(Node<'t>),
    And(Node<'t>, Node<'t>),
    /// `a || b`, `a ?? b`, `a or b`.
    Or(Node<'t>, Node<'t>),
    /// Holds when the operand is absent: `x === undefined`, `x is None`, `isnothing(x)`.
    Missing(Node<'t>),
    /// The operand itself: parentheses, `await`, `x !== undefined`.
    Same(Node<'t>),
    /// Text taken from the operand: `src.slice(…)`, `src[i]`.
    Derived(Node<'t>),
    /// Text joined from both: `a + b`.
    Join(Node<'t>, Node<'t>),
    Choose {
        cond: Node<'t>,
        then: Node<'t>,
        otherwise: Node<'t>,
    },
    /// `false`, `null`, `undefined`, `None`, `nothing`, `""`.
    Falsy,
    Other,
}

/// `a && b`, `a || b`, `a + b`, and `x == <falsy>` / `x != <falsy>` either
/// way round, where each side reads as `value` reads it: the operators every
/// grammar names alike, with fields `left`, `operator` and `right`.
pub fn binary<'t, 's>(node: Node<'t>, text: &'s str, value: fn(Node<'t>, &'s str) -> Value<'t, 's>) -> Value<'t, 's> {
    let field = |name: &str| node.child_by_field_name(name);
    let (Some(left), Some(op), Some(right)) = (field("left"), field("operator"), field("right")) else {
        return Value::Other;
    };
    let falsy = |n: Node<'t>| matches!(value(n, text), Value::Falsy);
    let other = if falsy(right) { Some(left) } else { falsy(left).then_some(right) };
    match op.kind() {
        "&&" => Value::And(left, right),
        "||" => Value::Or(left, right),
        "+" => Value::Join(left, right),
        "==" => other.map_or(Value::Other, Value::Missing),
        "!=" => other.map_or(Value::Other, Value::Same),
        _ => Value::Other,
    }
}

/// Every node under `node`, itself included, in source order.
pub fn descendants(node: Node) -> Vec<Node> {
    let mut out = Vec::new();
    let mut cursor = node.walk();
    loop {
        out.push(cursor.node());
        if cursor.goto_first_child() {
            continue;
        }
        loop {
            if cursor.node().id() == node.id() {
                return out;
            }
            if cursor.goto_next_sibling() {
                break;
            }
            if !cursor.goto_parent() {
                return out;
            }
        }
    }
}

/// The local names `node` refers to.
pub fn names_in<'s>(gates: &Gates, node: Node, text: &'s str) -> Vec<&'s str> {
    descendants(node)
        .into_iter()
        .filter_map(|n| match (gates.value)(n, text) {
            Value::Name(name) => Some(name),
            _ => None,
        })
        .collect()
}

/// Whether `node` refers to the local `name`.
pub fn mentions(gates: &Gates, node: Node, text: &str, name: &str) -> bool {
    names_in(gates, node, text).contains(&name)
}

/// The directory of a repository path: `""` at the root.
pub fn dirname(path: &str) -> &str {
    path.rfind('/').and_then(|i| path.get(..i)).unwrap_or_default()
}

/// `rel` (with `.` and `..` segments) from directory `dir`, normalized; a
/// path that climbs above the root keeps its leading `..`.
pub fn join(dir: &str, rel: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for segment in dir.split('/').chain(rel.split('/')) {
        match segment {
            "" | "." => {}
            ".." if parts.last().is_some_and(|p| *p != "..") => {
                parts.pop();
            }
            _ => parts.push(segment),
        }
    }
    parts.join("/")
}

/// The text of a `kind` string literal holding one `part` and nothing else:
/// `"X"` → `X`; an interpolation or an escape makes it no plain name.
pub fn sole_part<'s>(node: &Node, text: &'s str, kind: &str, part: &str) -> Option<&'s str> {
    let only = (node.kind() == kind && node.named_child_count() == 1).then(|| node.named_child(0))??;
    (only.kind() == part).then(|| text_of(&only, text))
}

/// The first named child of `node` that is not a comment.
pub fn first_named<'t>(node: &Node<'t>) -> Option<Node<'t>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor).find(|c| !c.kind().contains("comment"))
}

/// A number as each grammar names it: what an assertion pins besides strings.
const NUMBERS: &[&str] = &["number", "integer", "float", "integer_literal", "float_literal"];

/// The string and number literals in the outermost assertions of `tree`, as
/// written, in source order: what a test file pins (#94). `None` where the
/// language cannot say what an assertion is.
pub fn assertion_literals(pack: &Pack, tree: &Tree, text: &str) -> Option<Vec<String>> {
    let reads = pack.caps.gates?.reads?;
    let string = pack.caps.text.map(|t| t.literal);
    let mut out = Vec::new();
    let mut inside = 0;
    for node in descendants(tree.root_node()) {
        if node.start_byte() < inside || !(reads.assertion)(node, text) {
            continue;
        }
        inside = node.end_byte();
        // A string is one literal: what its template holds is part of it.
        let mut within = 0;
        for n in descendants(node) {
            if n.start_byte() < within {
                continue;
            }
            let is_string = string.is_some_and(|literal| literal(&n, text).is_some());
            if is_string || (n.child_count() == 0 && NUMBERS.contains(&n.kind())) {
                within = n.end_byte();
                out.push(text_of(&n, text).to_owned());
            }
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests;
