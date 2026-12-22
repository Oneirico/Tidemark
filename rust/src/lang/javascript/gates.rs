//! The `gates` capability for JavaScript and TypeScript (see ../gates.rs).
use tree_sitter::Node;

use crate::lang::gates::{Callee, Gates, Imports, Reads, Skips, Value, descendants, dirname, first_named, join};
use crate::lang::text_of;

pub(in crate::lang) static CAP: Option<&Gates> = Some(&Gates {
    value,
    string,
    callee,
    assignments: ASSIGNMENTS,
    top: &["variable_declarator", "lexical_declaration", "variable_declaration", "export_statement"],
    skips: Some(&Skips { sites: SITES, runs_when_set: false, held }),
    reads: Some(&Reads { read, assertion, negated, loops: LOOPS }),
    imports: Some(&Imports { query: IMPORTS, relative, tail, submodule: None, index: "index", folders: None }),
});

const ASSIGNMENTS: &str = r"
(variable_declarator name: (identifier) @name value: (_) @value)
(assignment_expression left: (identifier) @name right: (_) @value)
";

// `{ skip: … }` on a test or suite, vitest's `.skipIf(…)`, and a test that
// skips itself first thing: `if (…) t.skip()`, `if (…) return this.skip()`.
const SITES: &str = r#"
(pair key: (property_identifier) @key value: (_) @cond (#eq? @key "skip"))
(call_expression
  function: (member_expression property: (property_identifier) @key)
  arguments: (arguments . (_) @cond)
  (#eq? @key "skipIf"))
(if_statement
  condition: (parenthesized_expression (_) @cond)
  consequence: [
    (expression_statement (call_expression function: (member_expression property: (property_identifier) @key)))
    (return_statement (call_expression function: (member_expression property: (property_identifier) @key)))
    (statement_block . [
      (expression_statement (call_expression function: (member_expression property: (property_identifier) @key)))
      (return_statement (call_expression function: (member_expression property: (property_identifier) @key)))
    ])
  ]
  (#eq? @key "skip"))
"#;

const LOOPS: &str = "(for_in_statement left: (identifier) @name right: (_) @over)";

const IMPORTS: &str = r#"
(import_statement
  (import_clause (named_imports (import_specifier name: (_) @name alias: (_)? @alias)))
  source: (string (string_fragment) @module))
(import_statement source: (string (string_fragment) @module))
(export_statement source: (string (string_fragment) @module))
(call_expression
  function: (identifier) @require
  arguments: (arguments . (string (string_fragment) @module))
  (#eq? @require "require"))
(call_expression function: (import) arguments: (arguments . (string (string_fragment) @module)))
"#;

fn value<'t, 's>(node: Node<'t>, text: &'s str) -> Value<'t, 's> {
    let field = |name: &str| node.child_by_field_name(name);
    match node.kind() {
        "identifier" => Value::Name(text_of(&node, text)),
        "undefined" | "null" | "false" => Value::Falsy,
        "string" | "template_string" if string(node, text).is_some_and(|s| s.is_empty()) => Value::Falsy,
        "parenthesized_expression"
        | "await_expression"
        | "non_null_expression"
        | "as_expression"
        | "satisfies_expression" => first_named(&node).map_or(Value::Other, Value::Same),
        "unary_expression" => match (field("operator").map(|o| o.kind()), field("argument")) {
            (Some("!"), Some(arg)) => Value::Not(arg),
            _ => Value::Other,
        },
        "binary_expression" => binary(node, text),
        "ternary_expression" => match (field("condition"), field("consequence"), field("alternative")) {
            (Some(cond), Some(then), Some(otherwise)) => Value::Choose { cond, then, otherwise },
            _ => Value::Other,
        },
        "member_expression" => match (field("object"), field("property")) {
            (Some(object), Some(property)) if is_env(&object, text) => Value::Env(text_of(&property, text)),
            (Some(object), _) => Value::Derived(object),
            _ => Value::Other,
        },
        "subscript_expression" => match (field("object"), field("index").and_then(|i| fragment(&i, text))) {
            (Some(object), Some(name)) if is_env(&object, text) => Value::Env(name),
            (Some(object), _) => Value::Derived(object),
            _ => Value::Other,
        },
        // `src.slice(…)`: text taken from `src`.
        "call_expression" => match field("function").filter(|f| f.kind() == "member_expression") {
            Some(member) => member.child_by_field_name("object").map_or(Value::Other, Value::Derived),
            None => Value::Other,
        },
        _ => Value::Other,
    }
}

fn binary<'t, 's>(node: Node<'t>, text: &'s str) -> Value<'t, 's> {
    let (Some(left), Some(op), Some(right)) =
        (node.child_by_field_name("left"), node.child_by_field_name("operator"), node.child_by_field_name("right"))
    else {
        return Value::Other;
    };
    let falsy = |n: Node| matches!(value(n, text), Value::Falsy);
    // The side compared with nothing: `x === undefined` is about `x`.
    let other = if falsy(right) { Some(left) } else { falsy(left).then_some(right) };
    match op.kind() {
        "&&" => Value::And(left, right),
        "||" | "??" => Value::Or(left, right),
        "+" => Value::Join(left, right),
        "===" | "==" => other.map_or(Value::Other, Value::Missing),
        "!==" | "!=" => other.map_or(Value::Other, Value::Same),
        _ => Value::Other,
    }
}

fn is_env(object: &Node, text: &str) -> bool {
    matches!(text_of(object, text), "process.env" | "import.meta.env")
}

/// The one fragment of a plain string: `"X"` → `X`.
fn fragment<'s>(node: &Node, text: &'s str) -> Option<&'s str> {
    let only = (node.kind() == "string" && node.named_child_count() == 1).then(|| node.named_child(0))??;
    (only.kind() == "string_fragment").then(|| text_of(&only, text))
}

fn string(node: Node, text: &str) -> Option<String> {
    if !matches!(node.kind(), "string" | "template_string") {
        return None;
    }
    let mut cursor = node.walk();
    let parts: Vec<Node> = node.named_children(&mut cursor).collect();
    // A template with `${…}` is built at run time: not one value.
    if parts.iter().any(|p| p.kind() == "template_substitution") {
        return None;
    }
    Some(parts.iter().map(|p| text_of(p, text)).collect())
}

fn callee<'s>(node: Node, text: &'s str) -> Option<Callee<'s>> {
    if node.kind() != "call_expression" {
        return None;
    }
    let function = node.child_by_field_name("function")?;
    match function.kind() {
        "identifier" => Some(Callee { name: text_of(&function, text), qualified: false }),
        "member_expression" => {
            let property = function.child_by_field_name("property")?;
            Some(Callee { name: text_of(&property, text), qualified: true })
        }
        _ => None,
    }
}

fn read(callee: &Callee) -> bool {
    matches!(callee.name, "readFile" | "readFileSync")
}

/// The name a chain of calls and members starts from: `expect` in
/// `expect(a).not.toBe(b)`, `it` in `it.each(t)(…)`.
fn root<'s>(node: Node, text: &'s str) -> Option<&'s str> {
    match node.kind() {
        "identifier" => Some(text_of(&node, text)),
        "member_expression" => root(node.child_by_field_name("object")?, text),
        "call_expression" => root(node.child_by_field_name("function")?, text),
        _ => None,
    }
}

/// Whether `node` is the last link of its chain: `expect(a).toBe(b)`, not
/// the `expect(a)` inside it.
fn outermost(node: &Node) -> bool {
    let Some(parent) = node.parent() else { return true };
    let by = |field: &str| parent.child_by_field_name(field).is_some_and(|c| c.id() == node.id());
    !((parent.kind() == "member_expression" && by("object")) || (parent.kind() == "call_expression" && by("function")))
}

fn assertion(node: Node, text: &str) -> bool {
    node.kind() == "call_expression"
        && outermost(&node)
        && node
            .child_by_field_name("function")
            .and_then(|f| root(f, text))
            .is_some_and(|r| matches!(r, "assert" | "expect"))
}

const BANS: &[&str] =
    &["doesNotMatch", "notEqual", "notStrictEqual", "notDeepEqual", "notDeepStrictEqual", "not", "toBeFalsy"];

fn negated(node: Node, text: &str) -> bool {
    // `assert.equal(src.includes(x), false)`, `expect(src.indexOf(x)).toBe(-1)`
    let expects_absence = node
        .child_by_field_name("arguments")
        .and_then(|a| crate::lang::functions::last_named(&a))
        .is_some_and(|a| a.kind() == "false" || text_of(&a, text) == "-1");
    expects_absence
        || descendants(node).into_iter().any(|n| match n.kind() {
            "property_identifier" => BANS.contains(&text_of(&n, text)),
            "unary_expression" => n.child_by_field_name("operator").is_some_and(|o| o.kind() == "!"),
            // `src.indexOf(x) === -1`
            "binary_expression" => n.child_by_field_name("right").is_some_and(|r| text_of(&r, text) == "-1"),
            _ => false,
        })
}

/// A test, not a suite: `it(…)`, `test.each(t)(…)` — once per chain.
fn is_test(node: &Node, text: &str) -> bool {
    node.kind() == "call_expression"
        && outermost(node)
        && node.child_by_field_name("function").and_then(|f| root(f, text)).is_some_and(|r| matches!(r, "it" | "test"))
}

/// The enclosing test holds back itself; a suite, every test inside it.
fn held(cond: Node, text: &str) -> usize {
    let mut at = cond.parent();
    while let Some(node) = at {
        let name = (node.kind() == "call_expression")
            .then(|| node.child_by_field_name("function").and_then(|f| root(f, text)))
            .flatten();
        match name {
            Some("it" | "test") => return 1,
            Some("describe" | "suite") => {
                let mut suite = node;
                while !outermost(&suite) {
                    let Some(up) = suite.parent() else { break };
                    suite = up;
                }
                return descendants(suite).iter().filter(|n| is_test(n, text)).count().max(1);
            }
            _ => at = node.parent(),
        }
    }
    1
}

const EXTENSIONS: &[&str] = &[".tsx", ".ts", ".jsx", ".js", ".mjs", ".cjs", ".mts", ".cts"];

/// `./a.js` from `src/b.ts` is `src/a`; `./lib` may be `./lib/index`.
fn relative(spec: &str, from: &str) -> Option<String> {
    if !spec.starts_with("./") && !spec.starts_with("../") {
        return None;
    }
    let joined = join(dirname(from), spec);
    let bare = EXTENSIONS.iter().find_map(|e| joined.strip_suffix(e)).unwrap_or(&joined);
    Some(bare.strip_suffix("/index").unwrap_or(bare).to_owned())
}

/// An alias root (`@/lib/x`, `~/lib/x`) names a path under the project.
fn tail(spec: &str) -> String {
    let bare = ["@/", "~/", "#/"].iter().find_map(|p| spec.strip_prefix(p)).unwrap_or(spec);
    bare.trim_start_matches('/').to_owned()
}
