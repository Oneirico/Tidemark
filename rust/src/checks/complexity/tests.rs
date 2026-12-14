use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::*;
use crate::checks::finding::Scope;
use crate::lang::pack_of;

pub(super) fn run(rel: &str, lines: &[&str], settings: Value) -> Vec<Finding> {
    let pack = pack_of(rel).unwrap();
    let is_test = rel.contains(".test.");
    let text = lines.join("\n");
    let file = SourceFile::new(PathBuf::from(rel), rel.to_owned(), pack, is_test, Scope::Runtime, text);
    assert!(file.parsed().issues.is_empty(), "{rel} parses clean");
    let files = [file];
    let ctx = Ctx::new(Path::new("."), &files);
    let settings = settings.as_object().unwrap().clone();
    Complexity.validate(&settings).unwrap();
    Complexity
        .run(&ctx, &settings)
        .into_iter()
        .filter_map(|o| match o {
            Output::Finding(f) => Some(f),
            _ => None,
        })
        .collect()
}

/// `key:measure` of each finding of `rule`, sorted.
pub(super) fn got(fs: &[Finding], rule: &str) -> Vec<String> {
    let mut out: Vec<String> =
        fs.iter().filter(|f| f.rule == rule).map(|f| format!("{}:{}", f.key, f.measure.unwrap())).collect();
    out.sort();
    out
}

const NONE: [&str; 0] = [];

#[test]
fn cyclomatic_counts_branches_loops_cases_and_short_circuits_and_names_the_function() {
    let src = [
        "export function route(a, b) {",
        "  if (a0) x();",
        "  if (a1) x();",
        "  if (a2) x();",
        "  for (const x of b) y(x);",
        "  while (b) b--;",
        "  switch (a) { case 1: break; case 2: break; default: }",
        "  try { z(); } catch (e) { w(); }",
        "  const v = a && b || c;",
        "  return a ? 1 : 2;",
        "}",
        "const flat = () => {",
        "  return 1;",
        "};",
    ];
    // 1 + 3 if + for + while + 2 case + catch + && + || + ?: = 12
    assert_eq!(got(&run("src/r.ts", &src, json!({ "maxComplexity": 11 })), "cyclomatic"), ["route:12"]);
    assert_eq!(got(&run("src/r.ts", &src, json!({ "maxComplexity": 12 })), "cyclomatic"), NONE);
}

#[test]
fn optional_chaining_a_promise_catch_and_typescript_optionals_are_not_decisions() {
    let src = [
        "export function quiet(a?: string, o?: { k?: number }) {",
        "  const v = o?.k;",
        "  const t: { m?: string } = {};",
        "  load().catch((e) => e);",
        "  const f = (x?: number) => x;",
        "  return v;",
        "}",
    ];
    assert_eq!(got(&run("src/q.ts", &src, json!({ "maxComplexity": 1 })), "cyclomatic"), NONE);
}

#[test]
fn python_counts_if_elif_for_while_except_and_or_and_a_nested_def_is_measured_on_its_own() {
    let src = [
        "def outer(a, b):",
        "    if a and b:",
        "        pass",
        "    elif a or b:",
        "        pass",
        "    for x in b:",
        "        pass",
        "    try:",
        "        pass",
        "    except ValueError:",
        "        pass",
        "    def inner(c):",
        "        if c:",
        "            pass",
        "        if not c:",
        "            pass",
        "    return [y for y in b if y]",
        "",
    ];
    // outer: 1 + if, and, elif, or, for, except, for, if = 9; inner: 1 + 2 = 3
    assert_eq!(got(&run("src/m.py", &src, json!({ "maxComplexity": 2 })), "cyclomatic"), ["inner:3", "outer:9"]);
}

#[test]
fn julia_counts_if_elseif_for_while_catch_short_circuits_and_the_ternary() {
    let src = [
        "function pick(a, b)",
        "    if a && b",
        "        1",
        "    elseif a || b",
        "        2",
        "    end",
        "    for x in b",
        "    end",
        "    y = a ? 1 : 2",
        "    xs[end]",
        "end",
        "",
    ];
    assert_eq!(got(&run("src/p.jl", &src, json!({ "maxComplexity": 2 })), "cyclomatic"), ["pick:7"]);
}

#[test]
fn nesting_is_the_deepest_block_and_an_else_if_chain_is_one_level() {
    let js = [
        "function deep(a) {",
        "  if (a) {",
        "    for (const b of a) {",
        "      while (b) {",
        "        if (b.c) {",
        "          try {",
        "            x();",
        "          } catch (e) {}",
        "        }",
        "      }",
        "    }",
        "  }",
        "}",
        "function chain(a) {",
        "  if (a === 1) {",
        "    x();",
        "  } else if (a === 2) {",
        "    y();",
        "  } else if (a === 3) {",
        "    z();",
        "  } else {",
        "    w();",
        "  }",
        "}",
        "function literal() {",
        "  const o = { a: { b: { c: { d: { e: 1 } } } } };",
        "  return o;",
        "}",
    ];
    assert_eq!(got(&run("src/d.ts", &js, json!({})), "nesting"), ["deep:5"]);
    assert_eq!(got(&run("src/d.ts", &js, json!({ "maxNesting": 1 })), "nesting"), ["deep:5"]);
    let py = [
        "def deep(a):",
        "    if a:",
        "        for b in a:",
        "            while b:",
        "                with b:",
        "                    if b.c:",
        "                        try:",
        "                            x()",
        "                        except E:",
        "                            pass",
        "",
    ];
    assert_eq!(got(&run("src/d.py", &py, json!({})), "nesting"), ["deep:5"]);
    let jl = [
        "function deep(a)",
        "    if a",
        "        for b in a",
        "            while b",
        "                if b.c",
        "                    try",
        "                        x()",
        "                    catch",
        "                    end",
        "                end",
        "            end",
        "        end",
        "    end",
        "end",
        "",
    ];
    assert_eq!(got(&run("src/d.jl", &jl, json!({})), "nesting"), ["deep:5"]);
}

#[test]
fn jsx_and_object_literals_in_a_component_are_not_control_blocks() {
    let src = [
        "export function View({ items }) {",
        "  return (",
        "    <ul>",
        "      {items.map((i) => (",
        "        <li key={i.id}>{i.ok && <b>{i.name}</b>}</li>",
        "      ))}",
        "    </ul>",
        "  );",
        "}",
    ];
    assert_eq!(got(&run("src/v.tsx", &src, json!({ "maxNesting": 1 })), "nesting"), NONE);
}

#[test]
fn a_braceless_if_still_nests() {
    // The line scanner counted only braces, so `if (a) for (…) if (b) x();`
    // read as flat. The tree knows each statement holds the next.
    let src = ["function f(a) {", "  if (a) for (const b of a) if (b) x();", "}"];
    assert_eq!(got(&run("src/f.js", &src, json!({ "maxNesting": 2 })), "nesting"), ["f:3"]);
}

#[test]
fn bumpy_road_is_two_blocks_each_nested_two_deep_and_one_loop_with_two_ifs_is_one() {
    let bumpy = [
        "function bumpy(a) {",
        "  if (a) {",
        "    if (a.b) {",
        "      x();",
        "    }",
        "  }",
        "  y();",
        "  for (const c of a) {",
        "    if (c) {",
        "      z();",
        "    }",
        "  }",
        "}",
    ];
    let smooth = [
        "function smooth(a) {",
        "  for (const c of a) {",
        "    if (c.x) {",
        "      x();",
        "    }",
        "    if (c.y) {",
        "      y();",
        "    }",
        "  }",
        "}",
        "function branches(a) {",
        "  if (a) {",
        "    if (a.b) {",
        "      x();",
        "    }",
        "  } else {",
        "    if (a.c) {",
        "      y();",
        "    }",
        "  }",
        "}",
    ];
    assert_eq!(got(&run("src/b.ts", &bumpy, json!({})), "bumpy-road"), ["bumpy:2"]);
    assert_eq!(got(&run("src/s.ts", &smooth, json!({})), "bumpy-road"), NONE);
    let py = [
        "def bumpy(a):",
        "    if a:",
        "        for b in a:",
        "            x()",
        "    y()",
        "    while a:",
        "        if a.c:",
        "            z()",
        "    try:",
        "        pass",
        "    except E:",
        "        if a:",
        "            pass",
        "",
    ];
    assert_eq!(got(&run("src/b.py", &py, json!({})), "bumpy-road"), ["bumpy:3"]);
}

#[test]
fn parameters_are_counted_per_language_destructuring_is_one_and_self_and_cls_are_none() {
    let js = [
        "function many(a, b, c, d, e, f) {",
        "  return a;",
        "}",
        "const few = ({ a, b, c, d, e, f }, g) => {",
        "  return a;",
        "};",
        "function typed(a: Map<string, number>, b: (x: number, y: number) => void) {",
        "  return a;",
        "}",
    ];
    assert_eq!(got(&run("src/p.ts", &js, json!({})), "parameters"), ["many:6"]);
    let py = [
        "class C:",
        "    def method(self, a, b, c, d, e):",
        "        pass",
        "    def wide(self, a, b, c, d, e, *args, **kw):",
        "        pass",
        "    @classmethod",
        "    def make(cls, a, b, c, *, d, e):",
        "        pass",
        "",
    ];
    assert_eq!(got(&run("src/c.py", &py, json!({})), "parameters"), ["wide:7"]);
    let jl = ["function kw(a, b, c; d=1, e=2, f=3)", "    a", "end", ""];
    assert_eq!(got(&run("src/k.jl", &jl, json!({})), "parameters"), ["kw:6"]);
}

#[test]
fn conditional_is_one_condition_with_many_operators_at_its_own_line_and_a_ternary_is_not_one() {
    let js = [
        "function gate(a, b, c, d) {",
        "  if (a && b) x();",
        "  if (a && b || c && d) y();",
        "  return a && b && c && d;",
        "}",
    ];
    let fs = run("src/g.ts", &js, json!({}));
    let at: Vec<String> = fs
        .iter()
        .filter(|f| f.rule == "conditional")
        .map(|f| format!("{}:{}@{}", f.key, f.measure.unwrap(), f.line))
        .collect();
    assert_eq!(at, ["gate:3@3"]);
    let py = [
        "def gate(a, b, c, d):",
        "    if (a and b",
        "            or c and d):",
        "        pass",
        "    if (x if a else y):",
        "        pass",
        "",
    ];
    assert_eq!(got(&run("src/g.py", &py, json!({})), "conditional"), ["gate:3"]);
    let jl = ["function gate(a, b, c, d)", "    while a && b || c && d", "    end", "end", ""];
    assert_eq!(got(&run("src/g.jl", &jl, json!({})), "conditional"), ["gate:3"]);
}

#[test]
fn tests_are_skipped_unless_asked_and_the_key_is_the_name_never_the_line() {
    let src = ["function many(a, b, c, d, e, f) {", "  return a;", "}"];
    assert!(run("test/a.test.ts", &src, json!({})).is_empty());
    assert_eq!(got(&run("test/a.test.ts", &src, json!({ "tests": true })), "parameters"), ["many:6"]);
    let moved = ["", "", "", src[0], src[1], src[2]];
    let fs = run("src/a.ts", &moved, json!({}));
    assert_eq!((fs[0].key.as_str(), fs[0].line, fs[0].severity), ("many", 4, Severity::Low));
}

// Shell was skipped before it had functions (#93).
#[test]
fn a_shell_function_is_measured() {
    let found =
        run("a.sh", &["f() {", "  if a; then if b; then if c; then x; fi; fi; fi", "}"], json!({ "maxNesting": 1 }));
    assert_eq!(got(&found, "nesting"), ["f:3"]);
}

#[test]
fn settings_are_refused_by_name_and_type() {
    let refused = |v: Value| Complexity.validate(v.as_object().unwrap()).unwrap_err();
    assert_eq!(refused(json!({ "maxComplexty": 10 })), "maxComplexty: unknown setting");
    assert_eq!(refused(json!({ "maxNesting": 0 })), "maxNesting: must be an integer of at least 1");
    assert_eq!(refused(json!({ "tests": "yes" })), "tests: must be true or false");
    let all = json!({ "maxComplexity": 1, "maxNesting": 1, "maxBumps": 1, "bumpDepth": 1, "maxParameters": 1, "maxConditionOperators": 1, "tests": true });
    assert_eq!(Complexity.validate(all.as_object().unwrap()), Ok(()));
}
