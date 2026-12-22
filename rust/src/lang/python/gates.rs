//! The `gates` capability for Python (see ../gates.rs).
use tree_sitter::Node;

use crate::lang::gates::{Callee, Gates, Imports, Reads, Skips, Value, descendants, dirname, first_named, join};
use crate::lang::text_of;

pub(in crate::lang) static CAP: Option<&Gates> = Some(&Gates {
    value,
    string,
    callee,
    assignments: "(assignment left: (identifier) @name right: (_) @value)",
    top: &["assignment", "expression_statement"],
    skips: Some(&Skips { sites: SITES, runs_when_set: false, held }),
    reads: Some(&Reads { read, assertion, negated, loops: LOOPS }),
    imports: Some(&Imports {
        query: IMPORTS,
        relative,
        tail,
        submodule: Some(submodule),
        index: "__init__",
        folders: None,
    }),
});

// `skipif(cond, …)` however it is reached (a decorator, `pytestmark`, a named
// mark), and a test or fixture that skips first thing: `if …: pytest.skip()`.
const SITES: &str = r#"
(call
  function: [(identifier) @fn (attribute attribute: (identifier) @fn)]
  arguments: (argument_list . (_) @cond)
  (#match? @fn "^skip[iI]f$"))
(if_statement
  condition: (_) @cond
  consequence: (block . (expression_statement
    (call function: (attribute object: (identifier) @module attribute: (identifier) @fn))))
  (#eq? @module "pytest")
  (#eq? @fn "skip"))
"#;

const LOOPS: &str = "(for_statement left: (identifier) @name right: (_) @over)";

const IMPORTS: &str = r"
(import_statement name: (dotted_name) @module)
(import_statement name: (aliased_import name: (dotted_name) @module))
(import_from_statement module_name: (_) @module name: (dotted_name) @name)
(import_from_statement
  module_name: (_) @module
  name: (aliased_import name: (dotted_name) @name alias: (identifier) @alias))
(import_from_statement module_name: (_) @module (wildcard_import))
";

fn value<'t, 's>(node: Node<'t>, text: &'s str) -> Value<'t, 's> {
    let field = |name: &str| node.child_by_field_name(name);
    match node.kind() {
        "identifier" if !is_member(&node) => Value::Name(text_of(&node, text)),
        "none" | "false" => Value::Falsy,
        "string" if string(node, text).is_some_and(|s| s.is_empty()) => Value::Falsy,
        "parenthesized_expression" | "await" => first_named(&node).map_or(Value::Other, Value::Same),
        "not_operator" => field("argument").map_or(Value::Other, Value::Not),
        "boolean_operator" => match (field("left"), field("operator").map(|o| o.kind()), field("right")) {
            (Some(l), Some("and"), Some(r)) => Value::And(l, r),
            (Some(l), Some("or"), Some(r)) => Value::Or(l, r),
            _ => Value::Other,
        },
        "comparison_operator" => comparison(node, text),
        "call" => call(node, text),
        "attribute" => match (field("object"), field("attribute")) {
            (Some(object), Some(name)) => match imported(&object, text) {
                Some(module) => Value::Imported { module, name: text_of(&name, text) },
                None => Value::Derived(object),
            },
            _ => Value::Other,
        },
        "subscript" => match (field("value"), field("subscript").and_then(|s| content(&s, text))) {
            (Some(object), Some(name)) if is_environ(&object, text) => Value::Env(name),
            (Some(object), _) => Value::Derived(object),
            _ => Value::Other,
        },
        "binary_operator" => match (field("left"), field("operator").map(|o| o.kind()), field("right")) {
            (Some(l), Some("+"), Some(r)) => Value::Join(l, r),
            _ => Value::Other,
        },
        // `a if cond else b`
        "conditional_expression" => match (node.named_child(0), node.named_child(1), node.named_child(2)) {
            (Some(then), Some(cond), Some(otherwise)) => Value::Choose { cond, then, otherwise },
            _ => Value::Other,
        },
        _ => Value::Other,
    }
}

/// `b` in `a.b`, `reason` in `reason=…`: a name, not a reference to one.
fn is_member(node: &Node) -> bool {
    let Some(parent) = node.parent() else { return false };
    let field = match parent.kind() {
        "attribute" => "attribute",
        "keyword_argument" => "name",
        _ => return false,
    };
    parent.child_by_field_name(field).is_some_and(|c| c.id() == node.id())
}

fn is_environ(node: &Node, text: &str) -> bool {
    matches!(text_of(node, text), "os.environ" | "environ")
}

/// `__import__("pkg.mod")`: the module it names.
fn imported<'s>(node: &Node, text: &'s str) -> Option<&'s str> {
    let function = node.child_by_field_name("function").filter(|f| text_of(f, text) == "__import__")?;
    let args = function.next_named_sibling()?;
    content(&first_named(&args)?, text)
}

fn comparison<'t, 's>(node: Node<'t>, text: &'s str) -> Value<'t, 's> {
    let (Some(left), Some(op), Some(right)) =
        (node.named_child(0), node.child_by_field_name("operators"), node.named_child(1))
    else {
        return Value::Other;
    };
    // A chained comparison (`a < b < c`) is not one of these.
    if node.named_child_count() != 2 {
        return Value::Other;
    }
    let falsy = |n: Node| matches!(value(n, text), Value::Falsy);
    let other = if falsy(right) { Some(left) } else { falsy(left).then_some(right) };
    let membership = || content(&left, text).filter(|_| is_environ(&right, text));
    match op.kind() {
        // `"X" in os.environ` reads X as `.get` does.
        "in" => membership().map_or(Value::Other, Value::Env),
        "not in" => membership().map_or(Value::Other, Value::Unset),
        "is" | "==" => other.map_or(Value::Other, Value::Missing),
        "is not" | "!=" => other.map_or(Value::Other, Value::Same),
        _ => Value::Other,
    }
}

fn call<'t, 's>(node: Node<'t>, text: &'s str) -> Value<'t, 's> {
    let Some(function) = node.child_by_field_name("function") else { return Value::Other };
    let first = node.child_by_field_name("arguments").and_then(|a| first_named(&a));
    if matches!(text_of(&function, text), "os.environ.get" | "os.getenv" | "environ.get" | "getenv") {
        return first.and_then(|a| content(&a, text)).map_or(Value::Other, Value::Env);
    }
    match function.kind() {
        "attribute" => function.child_by_field_name("object").map_or(Value::Other, Value::Derived),
        _ => Value::Other,
    }
}

/// The text of a plain string with one part: `"X"` → `X`.
fn content<'s>(node: &Node, text: &'s str) -> Option<&'s str> {
    if node.kind() != "string" {
        return None;
    }
    let mut cursor = node.walk();
    let mut parts = node.named_children(&mut cursor).filter(|c| !matches!(c.kind(), "string_start" | "string_end"));
    match (parts.next(), parts.next()) {
        (Some(only), None) if only.kind() == "string_content" => Some(text_of(&only, text)),
        _ => None,
    }
}

fn string(node: Node, text: &str) -> Option<String> {
    if node.kind() != "string" {
        return None;
    }
    let mut cursor = node.walk();
    let parts: Vec<Node> = node.named_children(&mut cursor).collect();
    // An f-string with `{…}` is built at run time: not one value.
    if parts.iter().any(|p| p.kind() == "interpolation") {
        return None;
    }
    Some(parts.iter().filter(|p| p.kind() == "string_content").map(|p| text_of(p, text)).collect())
}

fn callee<'s>(node: Node, text: &'s str) -> Option<Callee<'s>> {
    if node.kind() != "call" {
        return None;
    }
    let function = node.child_by_field_name("function")?;
    match function.kind() {
        "identifier" => Some(Callee { name: text_of(&function, text), qualified: false }),
        "attribute" => {
            let name = function.child_by_field_name("attribute")?;
            Some(Callee { name: text_of(&name, text), qualified: true })
        }
        _ => None,
    }
}

fn read(callee: &Callee) -> bool {
    matches!((callee.name, callee.qualified), ("open" | "read_text", _) | ("read_bytes", true))
}

fn assertion(node: Node, text: &str) -> bool {
    match node.kind() {
        "assert_statement" => true,
        "call" => node
            .child_by_field_name("function")
            .is_some_and(|f| text_of(&f, text).strip_prefix("self.assert").is_some_and(|rest| !rest.contains('.'))),
        _ => false,
    }
}

fn negated(node: Node, text: &str) -> bool {
    if node.kind() == "assert_statement" && first_named(&node).is_some_and(|e| e.kind() == "not_operator") {
        return true;
    }
    descendants(node).into_iter().any(|n| match n.kind() {
        "comparison_operator" => n.child_by_field_name("operators").is_some_and(|o| match o.kind() {
            "not in" => true,
            "==" => n.named_child(1).is_some_and(|r| text_of(&r, text) == "-1"),
            _ => false,
        }),
        "call" => callee(n, text).is_some_and(|c| c.name.starts_with("assertNot") || c.name == "assertFalse"),
        _ => false,
    })
}

fn name_of<'s>(node: &Node, text: &'s str) -> &'s str {
    node.child_by_field_name("name").map_or("", |n| text_of(&n, text))
}

/// The `def test…` under `node`.
fn tests_in(node: Node, text: &str) -> usize {
    descendants(node)
        .into_iter()
        .filter(|n| n.kind() == "function_definition" && name_of(n, text).starts_with("test"))
        .count()
}

/// What a decorator holds back: its test, or every test of its class.
fn decorated(definition: Node, text: &str) -> usize {
    if definition.kind() == "class_definition" { tests_in(definition, text) } else { 1 }
}

/// A skip a test or fixture makes first thing: the test, or every test
/// taking the fixture; at module level, the module.
fn enclosing(node: Node, text: &str) -> usize {
    let mut at = node.parent();
    while let Some(n) = at {
        if n.kind() == "function_definition" {
            let name = name_of(&n, text);
            if name.starts_with("test") {
                return 1;
            }
            let root = top(n);
            let takes = |d: &Node| {
                d.kind() == "function_definition"
                    && name_of(d, text).starts_with("test")
                    && d.child_by_field_name("parameters").is_some_and(|p| {
                        descendants(p).iter().any(|i| i.kind() == "identifier" && text_of(i, text) == name)
                    })
            };
            return descendants(root).iter().filter(|d| takes(d)).count().max(1);
        }
        at = n.parent();
    }
    tests_in(top(node), text)
}

fn top(node: Node) -> Node {
    let mut at = node;
    while let Some(up) = at.parent() {
        at = up;
    }
    at
}

/// The tests a mark applied to: `@pytest.mark.skipif(…)` on a test or class,
/// `pytestmark = …` on its module or class, `needs_db = pytest.mark.skipif(…)`
/// on what `@needs_db` decorates.
fn held(cond: Node, text: &str) -> usize {
    let Some(call) = cond.parent().filter(|p| p.kind() == "argument_list").and_then(|a| a.parent()) else {
        return enclosing(cond, text);
    };
    let mut at = call.parent();
    while let Some(n) = at {
        match n.kind() {
            "decorator" => {
                return n.parent().and_then(|d| d.child_by_field_name("definition")).map_or(1, |d| decorated(d, text));
            }
            "assignment" => {
                let name = n.child_by_field_name("left").map_or("", |l| text_of(&l, text));
                let scope = n.parent().and_then(|s| s.parent()).unwrap_or(n);
                if name == "pytestmark" {
                    return tests_in(scope, text);
                }
                return marked(top(n), name, text);
            }
            "list" | "tuple" | "expression_statement" => at = n.parent(),
            _ => break,
        }
    }
    enclosing(call, text)
}

/// Every test `@name` decorates.
fn marked(root: Node, name: &str, text: &str) -> usize {
    descendants(root)
        .into_iter()
        .filter(|d| d.kind() == "decorator" && first_named(d).is_some_and(|m| text_of(&m, text) == name))
        .filter_map(|d| d.parent()?.child_by_field_name("definition"))
        .map(|def| decorated(def, text))
        .sum()
}

/// `.a.b` from `pkg/m.py` is `pkg/a/b`; each further dot climbs one directory.
fn relative(spec: &str, from: &str) -> Option<String> {
    let rest = spec.trim_start_matches('.');
    let dots = spec.len() - rest.len();
    if dots == 0 {
        return None;
    }
    let mut dir = dirname(from);
    for _ in 1..dots {
        dir = dirname(dir);
    }
    Some(join(dir, &rest.replace('.', "/")))
}

fn tail(spec: &str) -> String {
    spec.replace('.', "/").trim_start_matches('/').to_owned()
}

/// `from pkg import mod` may import a module, not a name.
fn submodule(module: &str, name: &str) -> String {
    if module.ends_with('.') { format!("{module}{name}") } else { format!("{module}.{name}") }
}
