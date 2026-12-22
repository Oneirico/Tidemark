//! The `gates` capability for Go (see ../gates.rs).
//!
//! - `dark-tests`: a test that skips, or returns early, when a variable is
//!   unset (`if os.Getenv("X") == "" { t.Skip(…) }`, `if _, ok :=
//!   os.LookupEnv("X"); !ok { t.SkipNow() }`), in the test or in a helper it
//!   calls (`t.Skip` ends the test that called the helper). And a build
//!   constraint naming one tag of the repository's own (`//go:build
//!   integration`): plain `go test` never builds the file, so its tests wait
//!   for `-tags integration` as an env-gated test waits for its variable, and
//!   the tag stands where the variable would. A constraint of the toolchain's
//!   (`linux`, `cgo`, `go1.21`) is set by the platform, `ignore` is never set
//!   by convention, and `!tag` builds by default: none is a gate. A
//!   constraint with `||` or two tags of its own is not read: one gate names
//!   one condition. `testing.Short()` skips when `-short` IS passed, so the
//!   test runs in a plain run: no gate.
//! - `source-pins`: `os.ReadFile`, `ioutil.ReadFile` and `os.Open` of a
//!   literal path, asserted on with testify (`assert.Contains`) or with an
//!   `if` that fails the test (`if !strings.Contains(…) { t.Error(…) }`).
//! - `test-only-code`: what each file imports, as written. An import names a
//!   package, a folder, by a path `go.mod` maps onto the repository; only a
//!   package under `internal/` is judged, as nothing outside the module can
//!   import it, where any other may be a library's API (`Folders`).
use tree_sitter::Node;

use crate::lang::gates::{
    Callee, Folders, Gates, Imports, Reads, Skips, Value, binary, descendants, first_named, sole_part,
};
use crate::lang::text_of;

pub(in crate::lang) static CAP: Option<&Gates> = Some(&Gates {
    value,
    string,
    callee,
    assignments: ASSIGNMENTS,
    top: &["expression_list", "var_spec", "var_spec_list", "var_declaration", "const_spec", "const_declaration"],
    skips: Some(&Skips { sites: SITES, runs_when_set: false, held }),
    reads: Some(&Reads { read, assertion, negated, loops: LOOPS }),
    imports: Some(&Imports {
        query: r"(import_spec path: (_ [(interpreted_string_literal_content) (raw_string_literal_content)] @module))",
        // Only GOPATH mode allows `./x`; `go.mod` places every other path.
        relative: |_, _| None,
        tail: str::to_owned,
        submodule: None,
        // A package is its folder, every file in it: no file stands for it.
        index: "",
        folders: Some(&Folders { manifest: &super::gomod::MANIFEST, private }),
    }),
});

/// Go refuses an import of `a/internal/b` from outside the tree rooted at `a`.
fn private(folder: &str) -> bool {
    folder.split('/').any(|segment| segment == "internal")
}

/// The first name of `a, err := f()` holds what `f` gives: the second is its
/// error, which holds no text. `LookupEnv`'s second, `ok`, says whether the
/// variable is set, and is bound too.
pub(super) const ASSIGNMENTS: &str = r#"
(short_var_declaration left: (expression_list . (identifier) @name) right: (expression_list . (_) @value .))
(assignment_statement left: (expression_list . (identifier) @name) right: (expression_list . (_) @value .))
(var_spec . (identifier) @name value: (expression_list . (_) @value .))
(const_spec . (identifier) @name value: (expression_list . (_) @value .))
(short_var_declaration
  left: (expression_list (_) . (identifier) @name .)
  right: (expression_list . (call_expression function: (selector_expression field: (field_identifier) @_f)) @value .)
  (#eq? @_f "LookupEnv"))
"#;

/// An `if` whose block ends by skipping the test, or by returning; a build
/// constraint. Each `if` is one or the other, never both: the last
/// statement is one.
pub(super) const SITES: &str = r#"
((if_statement
  condition: (_) @cond
  consequence: (block (statement_list
    (expression_statement (call_expression function: (selector_expression field: (field_identifier) @_skip))) .)))
 (#any-of? @_skip "Skip" "Skipf" "SkipNow"))
(if_statement condition: (_) @cond consequence: (block (statement_list (return_statement) .)))
((comment) @cond (#match? @cond "^//go:build "))
"#;

/// `for _, p := range paths`: the value, not the index.
pub(super) const LOOPS: &str = "(range_clause left: (expression_list (_) . (identifier) @name .) right: (_) @over)";

/// The methods of `testing.T` (and of `B`, `F`, `TB`) that skip the test.
const SKIPS: &[&str] = &["Skip", "Skipf", "SkipNow"];
/// The methods that fail it.
const FAILS: &[&str] = &["Error", "Errorf", "Fatal", "Fatalf", "Fail", "FailNow"];

fn value<'t, 's>(node: Node<'t>, text: &'s str) -> Value<'t, 's> {
    match node.kind() {
        "nil" | "false" => Value::Falsy,
        "interpreted_string_literal" | "raw_string_literal" if string(node, text).is_some_and(|s| s.is_empty()) => {
            Value::Falsy
        }
        "identifier" if text_of(&node, text) != "_" => Value::Name(text_of(&node, text)),
        "parenthesized_expression" => first_named(&node).map_or(Value::Other, Value::Same),
        "type_conversion_expression" => node.child_by_field_name("operand").map_or(Value::Other, Value::Same),
        "unary_expression" => {
            let operand = node.child_by_field_name("operand");
            match (node.child_by_field_name("operator").map(|o| o.kind()), operand) {
                (Some("!"), Some(x)) => Value::Not(x),
                (Some("*" | "&"), Some(x)) => Value::Same(x),
                _ => Value::Other,
            }
        }
        "binary_expression" => binary(node, text, value),
        "call_expression" => call(node, text),
        // `src[i:]`, `cfg.Path`: text taken from the operand.
        "selector_expression" | "index_expression" | "slice_expression" => {
            node.child_by_field_name("operand").map_or(Value::Other, Value::Derived)
        }
        "comment" => build_tag(node, text).map_or(Value::Other, Value::Unset),
        _ => Value::Other,
    }
}

/// `os.Getenv("X")` and `os.LookupEnv("X")` read X; `string(b)` and
/// `len(s)` are their operand as far as being empty goes; another call
/// derives its value from its first argument (`strings.Split(src, "\n")`),
/// or from its receiver when it has none (`buf.String()`).
fn call<'t, 's>(node: Node<'t>, text: &'s str) -> Value<'t, 's> {
    let Some(function) = node.child_by_field_name("function") else { return Value::Other };
    let first = node.child_by_field_name("arguments").and_then(|a| first_named(&a));
    match function.kind() {
        "identifier" if matches!(text_of(&function, text), "string" | "len") => first.map_or(Value::Other, Value::Same),
        "selector_expression" => {
            let (Some(operand), Some(field)) =
                (function.child_by_field_name("operand"), function.child_by_field_name("field"))
            else {
                return Value::Other;
            };
            let env = matches!(text_of(&operand, text), "os" | "syscall")
                && matches!(text_of(&field, text), "Getenv" | "LookupEnv");
            match (env, first) {
                (true, arg) => arg.and_then(|a| content(&a, text)).map_or(Value::Other, Value::Env),
                (false, Some(arg)) => Value::Derived(arg),
                (false, None) => Value::Derived(operand),
            }
        }
        _ => Value::Other,
    }
}

/// The text of a plain string with one part: `"X"` → `X`.
fn content<'s>(node: &Node, text: &'s str) -> Option<&'s str> {
    sole_part(node, text, "interpreted_string_literal", "interpreted_string_literal_content")
}

/// A string with no escape in it, as written between its quotes.
fn string(node: Node, text: &str) -> Option<String> {
    let part = match node.kind() {
        "interpreted_string_literal" => "interpreted_string_literal_content",
        "raw_string_literal" => "raw_string_literal_content",
        _ => return None,
    };
    let mut cursor = node.walk();
    let parts: Vec<Node> = node.named_children(&mut cursor).collect();
    if parts.iter().any(|p| p.kind() != part) {
        return None;
    }
    Some(parts.iter().map(|p| text_of(p, text)).collect())
}

/// The one tag of the repository's own that a build constraint above the
/// `package` clause requires (see the module's note).
fn build_tag<'s>(node: Node, text: &'s str) -> Option<&'s str> {
    node.parent().filter(|p| p.kind() == "source_file")?;
    let mut at = node.prev_sibling();
    while let Some(n) = at {
        if n.kind() == "package_clause" {
            return None;
        }
        at = n.prev_sibling();
    }
    let expr = text_of(&node, text).strip_prefix("//go:build ")?;
    if expr.contains(['|', '(', ')']) {
        return None;
    }
    let mut own = expr.split("&&").map(str::trim).filter(|t| !t.is_empty() && !t.starts_with('!') && !toolchain(t));
    let tag = own.next()?;
    own.next().is_none().then_some(tag)
}

/// GOOS and GOARCH values, and the tags the toolchain sets itself.
const TOOLCHAIN: &[&str] = &[
    "aix",
    "android",
    "darwin",
    "dragonfly",
    "freebsd",
    "hurd",
    "illumos",
    "ios",
    "js",
    "linux",
    "nacl",
    "netbsd",
    "openbsd",
    "plan9",
    "solaris",
    "wasip1",
    "windows",
    "zos",
    "386",
    "amd64",
    "arm",
    "arm64",
    "loong64",
    "mips",
    "mipsle",
    "mips64",
    "mips64le",
    "ppc64",
    "ppc64le",
    "riscv64",
    "s390x",
    "wasm",
    "unix",
    "cgo",
    "gc",
    "gccgo",
    "ignore",
];

fn toolchain(tag: &str) -> bool {
    TOOLCHAIN.contains(&tag) || tag.starts_with("go1.") || tag.starts_with("goexperiment.")
}

fn callee<'s>(node: Node, text: &'s str) -> Option<Callee<'s>> {
    if node.kind() != "call_expression" {
        return None;
    }
    let function = node.child_by_field_name("function")?;
    match function.kind() {
        "identifier" => Some(Callee { name: text_of(&function, text), qualified: false }),
        "selector_expression" => {
            Some(Callee { name: text_of(&function.child_by_field_name("field")?, text), qualified: true })
        }
        _ => None,
    }
}

/// `os.ReadFile`, `ioutil.ReadFile`, `fs.ReadFile`, and `os.Open`, whose
/// file is read through it.
fn read(callee: &Callee) -> bool {
    callee.qualified && matches!(callee.name, "ReadFile" | "Open")
}

/// A testify assertion (`assert.X`, `require.X`, a suite's
/// `s.Require().X`), or the condition of an `if` that fails the test.
fn assertion(node: Node, text: &str) -> bool {
    testify(node, text).is_some() || fails_when(node, text)
}

/// The testify method `node` calls.
fn testify<'s>(node: Node, text: &'s str) -> Option<&'s str> {
    let function = node.child_by_field_name("function").filter(|_| node.kind() == "call_expression")?;
    let operand = function.child_by_field_name("operand").filter(|_| function.kind() == "selector_expression")?;
    let lib = match operand.kind() {
        "identifier" => matches!(text_of(&operand, text), "assert" | "require"),
        // `s.Require().Contains(…)`, `s.Assert().Contains(…)`.
        "call_expression" => operand
            .child_by_field_name("function")
            .and_then(|f| f.child_by_field_name("field"))
            .is_some_and(|f| matches!(text_of(&f, text), "Assert" | "Require")),
        _ => false,
    };
    lib.then(|| function.child_by_field_name("field").map(|f| text_of(&f, text)))?
}

/// Whether `node` is the condition of an `if` whose block fails the test.
fn fails_when(node: Node, text: &str) -> bool {
    let Some(stmt) = node.parent().filter(|p| p.kind() == "if_statement") else { return false };
    if stmt.child_by_field_name("condition").is_none_or(|c| c.id() != node.id()) {
        return false;
    }
    let block = stmt.child_by_field_name("consequence").and_then(|b| first_named(&b));
    block.is_some_and(|list| {
        let mut cursor = list.walk();
        list.named_children(&mut cursor).any(|s| calls_method(s, text, FAILS))
    })
}

/// Whether a statement is a call of one of `methods` on a receiver.
fn calls_method(stmt: Node, text: &str, methods: &[&str]) -> bool {
    let call = (stmt.kind() == "expression_statement").then(|| first_named(&stmt)).flatten();
    let field = call.and_then(|c| c.child_by_field_name("function")).and_then(|f| f.child_by_field_name("field"));
    field.is_some_and(|f| methods.contains(&text_of(&f, text)))
}

/// A testify ban (`NotContains`, `False`, a `!` in its arguments), or an
/// `if` that fails when its condition holds and the condition holds when the
/// text appears: `if strings.Contains(src, "x") { t.Error(…) }`. A pin's
/// condition holds when the text is missing: `!strings.Contains(…)`,
/// `got != want`, `strings.Index(…) == -1`.
fn negated(node: Node, text: &str) -> bool {
    let bang = descendants(node)
        .into_iter()
        .any(|n| n.kind() == "unary_expression" && n.child_by_field_name("operator").is_some_and(|o| o.kind() == "!"));
    if let Some(m) = testify(node, text) {
        return m.starts_with("Not") || m == "False" || bang;
    }
    let missing = descendants(node).into_iter().filter(|n| n.kind() == "binary_expression").any(|n| {
        let (Some(op), Some(right)) = (n.child_by_field_name("operator"), n.child_by_field_name("right")) else {
            return false;
        };
        matches!((op.kind(), text_of(&right, text)), ("!=", _) | ("==", "-1") | ("<", "0"))
    });
    !(bang || missing)
}

/// The tests a gate holds back: every test of a file a build constraint
/// keeps out; the test an `if` is in; the tests that call a helper that
/// skips. A helper's early return skips no test.
fn held(cond: Node, text: &str) -> usize {
    if cond.kind() == "comment" {
        return cond.parent().map_or(0, |root| tests(root, text).len());
    }
    let mut at = cond.parent();
    while let Some(n) = at.filter(|n| n.parent().is_some_and(|p| p.kind() != "source_file")) {
        at = n.parent();
    }
    let Some(function) = at else { return 0 };
    if is_test(function, text) {
        return 1;
    }
    let skips = cond.parent().and_then(|s| s.child_by_field_name("consequence")).and_then(|b| first_named(&b));
    let skips = skips.is_some_and(|list| {
        let mut cursor = list.walk();
        list.named_children(&mut cursor).any(|s| calls_method(s, text, SKIPS))
    });
    let name = function.child_by_field_name("name").filter(|_| function.kind() == "function_declaration");
    let (Some(name), Some(root), true) = (name, function.parent(), skips) else { return 0 };
    let name = text_of(&name, text);
    tests(root, text).into_iter().filter(|t| calls(*t, text, name)).count()
}

/// The tests declared at the top of `root`.
fn tests<'t>(root: Node<'t>, text: &str) -> Vec<Node<'t>> {
    let mut cursor = root.walk();
    root.named_children(&mut cursor).filter(|n| is_test(*n, text)).collect()
}

fn is_test(node: Node, text: &str) -> bool {
    super::testing::CAP.is_some_and(|t| (t.definition)(node, text).is_some())
}

/// Whether `node` calls the function `name` of its own package.
fn calls(node: Node, text: &str, name: &str) -> bool {
    descendants(node).into_iter().any(|n| {
        n.kind() == "call_expression"
            && n.child_by_field_name("function").is_some_and(|f| f.kind() == "identifier" && text_of(&f, text) == name)
    })
}
