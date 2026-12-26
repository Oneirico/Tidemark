//! A JavaScript test whose own `try` swallows every assertion in it (see
//! ../../testing.rs, `Hollow`). Anything that may still fail the test passes it.
use std::collections::HashSet;

use tree_sitter::Node;

use crate::lang::text_of;

/// What says that `expect` and `assert` throw: the file binds them itself, or
/// uses Jest or Vitest. Jasmine's global `expect` looks the same and only
/// records a failure, which no `try` swallows.
pub(super) const NAMES: &str = r#"
(import_clause (identifier) @name (#any-of? @name "expect" "assert"))
(import_clause (namespace_import (identifier) @name (#any-of? @name "expect" "assert")))
(import_specifier !alias name: (identifier) @name (#any-of? @name "expect" "assert"))
(import_specifier alias: (identifier) @name (#any-of? @name "expect" "assert"))
(variable_declarator name: (identifier) @name value: (_) (#any-of? @name "expect" "assert"))
(variable_declarator
  name: (object_pattern (shorthand_property_identifier_pattern) @name (#any-of? @name "expect" "assert"))
  value: (_))
(member_expression object: (identifier) @name (#any-of? @name "jest" "vi"))
"#;

/// Methods of `expect` that fail the test without throwing where they stand.
const RECORDS: &[&str] = &["soft", "configure", "assertions", "hasAssertions"];

/// Assertions that hold whatever the code does, whitespace removed.
const HOLDS: &[&str] = &[
    "expect(true).toBe(true)",
    "expect(true).toEqual(true)",
    "expect(true).toBeTruthy()",
    "assert(true)",
    "assert.ok(true)",
];

/// Starts of the names, in lower case, of functions that throw when something
/// is not so, whether or not they are known to assert: helpers, and the
/// queries and waits of a UI test.
pub(super) const ASSERTING: &[&str] =
    &["expect", "assert", "should", "verify", "unreachable", "waitfor", "getby", "getallby", "findby", "findallby"];

/// What a parameter that tells the test it is over is called. Another one
/// passed on is a value (`parse(input)`).
pub(super) const SIGNALS: &[&str] = &["done", "resolve", "cb", "callback", "next", "end", "finish"];

/// Starts of the names, in lower case, of functions that only say what went
/// wrong. Another one given the failure in a handler may throw it again.
const SAYS: &[&str] = &["log", "print", "warn", "debug", "string"];

/// Where a node stands.
#[derive(Clone, Copy)]
struct Place {
    /// In the block of a `try` whose handler catches.
    covered: bool,
    /// In a loop that a swallowed failure keeps going until the test times out.
    looping: bool,
    /// In a handler.
    handling: bool,
    /// The operand of an `await`.
    awaited: bool,
    /// The function that holds it, by its body's id.
    scope: usize,
}

/// What the test tells to whom, to be judged once all of it is read.
#[derive(Default)]
struct Told<'s> {
    /// Plain parameters of the test and of the functions in it.
    params: HashSet<&'s str>,
    /// What assertions start with: `expect`, `assert`.
    roots: HashSet<&'s str>,
    /// Names called without an argument, or `SIGNALS` passed on, in a covered place,
    /// and those elsewhere.
    inside: HashSet<&'s str>,
    outside: HashSet<&'s str>,
    /// Names called with an argument, and the function that does.
    answers: Vec<(&'s str, usize)>,
    /// Functions that return a value, and those that swallow an assertion.
    returns: HashSet<usize>,
    swallows: HashSet<usize>,
    /// Variables the test declares, and those a handler writes to.
    declared: HashSet<&'s str>,
    written: HashSet<&'s str>,
    /// Variables given to a function that may fail over them: `report(errors)`.
    given: HashSet<&'s str>,
}

/// Whether nothing in `body` can fail the test: every assertion (`sites`) is
/// caught, and so is whatever else would fail it, in a handler or after it.
/// One walk down: asking each node for its parents is quadratic in a wide file.
pub(super) fn caught(body: Node, sites: &[Node], text: &str, names: &HashSet<&str>) -> bool {
    if sites.is_empty() || names.is_empty() {
        return false;
    }
    let sites: HashSet<usize> = sites.iter().map(Node::id).collect();
    let mut told = Told::default();
    if let Some(function) = body.parent() {
        params(function, text, &mut told.params);
    }
    let mut todo =
        vec![(body, Place { covered: false, looping: false, handling: false, awaited: false, scope: body.id() })];
    while let Some((at, place)) = todo.pop() {
        if at.kind() == "call_expression" && holds(at, text) {
            continue;
        }
        let escapes = if sites.contains(&at.id()) {
            !swallowed(at, place, text, &mut told)
        } else {
            fails(at, place, body.id(), text, &mut told)
        };
        if escapes {
            return false;
        }
        inside(at, place, text, &mut told.params, &mut todo);
    }
    told.nobody(names, body.id())
}

impl<'s> Told<'s> {
    fn hear(&mut self, name: &'s str, place: Place) {
        let seen = if place.covered { &mut self.inside } else { &mut self.outside };
        seen.insert(name);
    }

    /// `to` is written to: `failed = true`, `errors.push(e)`, `this.error = e`.
    fn write(&mut self, to: Node, place: Place, text: &'s str) {
        if place.handling {
            let mut root = to;
            while let Some(object) = root.child_by_field_name("object") {
                root = object;
            }
            // `this`, or what a call gave: nothing the test declares.
            self.written.insert(if root.kind() == "identifier" { text_of(&root, text) } else { "" });
        }
    }

    /// `callee` is given `args` after the `try`, and may fail over what they hold.
    fn give(&mut self, callee: Node, args: Node, place: Place, text: &'s str) {
        if place.covered || place.handling || only_says(callee, text) {
            return;
        }
        let mut cursor = args.walk();
        let names = args.named_children(&mut cursor).filter(|a| a.kind() == "identifier");
        self.given.extend(names.map(|a| text_of(&a, text)));
    }

    /// Whether nobody hears of the failure: no caller, no callback.
    fn nobody(&self, names: &HashSet<&str>, test: usize) -> bool {
        // `expect` as a parameter is the runner's own, which may only record.
        let throws = |root: &&str| {
            !self.params.contains(root)
                && (names.contains(root) || *root == "expect" && (names.contains("jest") || names.contains("vi")))
        };
        // `done()` only where nothing failed: the test times out when something did.
        let waits = |name: &&str| self.params.contains(name) && !self.outside.contains(name);
        // `done(e)`, or `cb(false)` in the function that swallowed.
        let answers = |(name, scope): &(&str, usize)| {
            self.params.contains(name) && (*scope == test || self.swallows.contains(scope))
        };
        !self.swallows.is_empty()
            && self.roots.iter().all(throws)
            && !self.inside.iter().any(waits)
            && !self.answers.iter().any(answers)
            && self.returns.is_disjoint(&self.swallows)
            // `errors.push(e)` on what the file holds: an `afterAll` may look at it.
            && self.written.iter().all(|name| self.declared.contains(name) || self.params.contains(name))
            && self.written.is_disjoint(&self.given)
    }
}

/// Puts what `at` holds on `todo`, with where it stands.
fn inside<'t, 's>(
    at: Node<'t>,
    place: Place,
    text: &'s str,
    names: &mut HashSet<&'s str>,
    todo: &mut Vec<(Node<'t>, Place)>,
) {
    let mut within = Place { awaited: at.kind() == "await_expression", ..place };
    match at.kind() {
        // It may run where nothing catches.
        "arrow_function"
        | "function_expression"
        | "function_declaration"
        | "method_definition"
        | "generator_function"
        | "generator_function_declaration" => {
            params(at, text, names);
            within = Place { covered: false, looping: false, awaited: false, scope: at.id(), ..place };
        }
        "catch_clause" => within.handling = true,
        "while_statement" | "do_statement" => within.looping = true,
        "for_statement" => {
            within.looping |= at.child_by_field_name("condition").is_none_or(|c| c.kind() == "empty_statement");
        }
        _ => {}
    }
    let block = at.child_by_field_name("handler").and(at.child_by_field_name("body")).map(|b| b.id());
    let mut cursor = at.walk();
    for child in at.named_children(&mut cursor) {
        let covered = within.covered || block == Some(child.id()) && !within.looping;
        todo.push((child, Place { covered, ..within }));
    }
}

/// The plain parameters of `function`: `done`, not `{ page }`.
pub(super) fn params<'s>(function: Node, text: &'s str, out: &mut HashSet<&'s str>) {
    out.extend(function.child_by_field_name("parameter").map(|p| text_of(&p, text)));
    let Some(list) = function.child_by_field_name("parameters") else { return };
    let mut cursor = list.walk();
    for param in list.named_children(&mut cursor) {
        // TypeScript wraps each in a node with its type.
        let name = param.child_by_field_name("pattern").unwrap_or(param);
        if name.kind() == "identifier" {
            out.insert(text_of(&name, text));
        }
    }
}

/// Whether the failure of the assertion `site` stays in the test's `try`.
fn swallowed<'s>(site: Node, place: Place, text: &'s str, told: &mut Told<'s>) -> bool {
    if !place.covered {
        return false;
    }
    let mut at = site;
    loop {
        let next = match at.kind() {
            "call_expression" => at.child_by_field_name("function"),
            "member_expression" => {
                let property = at.child_by_field_name("property").map_or("", |p| text_of(&p, text));
                // A promise nobody awaits fails after the `try` is left.
                if RECORDS.contains(&property) || matches!(property, "resolves" | "rejects" | "poll") && !place.awaited
                {
                    return false;
                }
                at.child_by_field_name("object")
            }
            "identifier" => {
                told.roots.insert(text_of(&at, text));
                told.swallows.insert(place.scope);
                return true;
            }
            _ => None,
        };
        let Some(next) = next else { return false };
        at = next;
    }
}

/// Whether `node`, which is no known assertion, can fail the test where it stands.
fn fails<'s>(node: Node, place: Place, test: usize, text: &'s str, told: &mut Told<'s>) -> bool {
    match node.kind() {
        "throw_statement" => !place.covered,
        "return_statement" => {
            let Some(value) = node.named_child(0).filter(|v| v.kind() != "comment") else { return false };
            told.returns.insert(place.scope);
            // The runner waits for a promise the test returns.
            place.scope == test && !matches!(value.kind(), "true" | "false" | "null" | "undefined" | "number")
        }
        "variable_declarator" => {
            told.declared.extend(node.child_by_field_name("name").map(|n| text_of(&n, text)));
            false
        }
        "assignment_expression" | "augmented_assignment_expression" => {
            let Some(left) = node.child_by_field_name("left") else { return false };
            told.write(left, place, text);
            left.child_by_field_name("property").is_some_and(|p| text_of(&p, text) == "exitCode")
        }
        "update_expression" => {
            if let Some(of) = node.child_by_field_name("argument") {
                told.write(of, place, text);
            }
            false
        }
        "call_expression" => calls(node, place, text, told),
        _ => false,
    }
}

fn calls<'s>(call: Node, place: Place, text: &'s str, told: &mut Told<'s>) -> bool {
    let (Some(callee), Some(args)) = (call.child_by_field_name("function"), call.child_by_field_name("arguments"))
    else {
        return false;
    };
    signals(args, place, text, told);
    told.give(callee, args, place, text);
    match callee.kind() {
        "identifier" => {
            let name = text_of(&callee, text);
            let given = args.named_child_count() > 0;
            if given {
                told.answers.push((name, place.scope));
            } else {
                told.hear(name, place);
            }
            let handled = given && place.handling && !place.covered;
            handled && !starts(name, SAYS) || stops(name, place)
        }
        "member_expression" => {
            let part = |field| callee.child_by_field_name(field);
            let (Some(object), Some(property)) = (part("object"), part("property")) else { return false };
            let name = text_of(&property, text);
            if matches!(name, "push" | "add" | "set" | "unshift") {
                told.write(object, place, text);
            }
            match text_of(&object, text) {
                "console" => false,
                "expect" if RECORDS.contains(&name) => true,
                "expect" | "assert" => !place.covered,
                _ => stops(name, place),
            }
        }
        _ => false,
    }
}

/// Notes each of `SIGNALS` that is passed on: `server.close(done)`.
fn signals<'s>(args: Node, place: Place, text: &'s str, told: &mut Told<'s>) {
    let mut cursor = args.walk();
    for arg in args.named_children(&mut cursor).filter(|a| a.kind() == "identifier") {
        let name = text_of(&arg, text);
        if SIGNALS.contains(&name) {
            told.hear(name, place);
        }
    }
}

/// `console.warn`, `logger.error`, `printAll`: whatever it is given, it throws nothing.
fn only_says(callee: Node, text: &str) -> bool {
    let of = callee.child_by_field_name("object").unwrap_or(callee);
    let name = text_of(&of, text);
    name == "console" || starts(name, SAYS)
}

/// Whether a function called `name` can fail the test from `place`. No `try`
/// stops `done.fail(e)`, `t.fail()`, `reject(e)` or `process.exit(1)`.
fn stops(name: &str, place: Place) -> bool {
    starts(name, &["fail"]) || matches!(name, "exit" | "reject") || !place.covered && starts(name, ASSERTING)
}

/// Whether `name` starts with one of `words`, whatever its case and
/// underscores before it.
pub(super) fn starts(name: &str, words: &[&str]) -> bool {
    let said = name.trim_start_matches('_').to_lowercase();
    words.iter().any(|word| said.starts_with(word))
}

/// Whether `call` is an assertion that cannot fail.
fn holds(call: Node, text: &str) -> bool {
    let said = text_of(&call, text);
    // Longer is none of them; reading every call whole is quadratic in a deep file.
    said.len() < 60 && HOLDS.contains(&said.split_whitespace().collect::<String>().as_str())
}
