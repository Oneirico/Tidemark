//! Per language: a clean function passes every rule, and one planted over each
//! limit in turn fails that rule alone (carried over from the health score's
//! cases, #59). Tight limits keep the planted functions short.
use serde_json::json;

use super::tests::run;

fn rules_of(rel: &str, lines: &[String]) -> Vec<String> {
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    let limits = json!({ "maxComplexity": 5, "maxNesting": 2, "maxBumps": 1, "bumpDepth": 2, "maxParameters": 2, "maxConditionOperators": 1 });
    run(rel, &lines, limits).into_iter().map(|f| f.rule).collect()
}

fn n(k: usize, line: impl Fn(usize) -> String) -> Vec<String> {
    (0..k).map(line).collect()
}

fn lines(parts: &[&[&str]]) -> Vec<String> {
    parts.iter().flat_map(|p| p.iter().map(|s| (*s).to_owned())).collect()
}

fn check(rel: &str, cases: Vec<(&str, Vec<String>)>) {
    for (rule, src) in cases {
        let want: Vec<String> = if rule == "clean" { Vec::new() } else { vec![rule.to_owned()] };
        assert_eq!(rules_of(rel, &src), want, "{rel}: {rule}");
    }
}

#[test]
fn typescript_one_rule_at_a_time() {
    let bump = ["  if (a) {", "    if (b) {", "      x();", "    }", "  }"];
    check(
        "src/h.ts",
        vec![
            ("clean", lines(&[&["function clean(a) {", "  if (a) x();", "  return a;", "}"]])),
            (
                "cyclomatic",
                [vec!["function cyclomatic(a) {".into()], n(5, |i| format!("  if (a{i}) x();")), vec!["}".into()]]
                    .concat(),
            ),
            (
                "nesting",
                lines(&[&[
                    "function nesting(a) {",
                    "  if (a) {",
                    "    if (b) {",
                    "      if (c) {",
                    "        x();",
                    "      }",
                    "    }",
                    "  }",
                    "}",
                ]]),
            ),
            ("bumpy-road", lines(&[&["function bumpy(a) {"], &bump, &bump, &["}"]])),
            ("parameters", lines(&[&["function parameters(a, b, c) {", "  return a;", "}"]])),
            ("conditional", lines(&[&["function conditional(a) {", "  if (a && b && c) x();", "}"]])),
        ],
    );
}

#[test]
fn python_one_rule_at_a_time() {
    let bump = ["    if a:", "        if b:", "            x()", "    y()"];
    check(
        "src/h.py",
        vec![
            ("clean", lines(&[&["def clean(a):", "    if a:", "        x()", "    return a"]])),
            (
                "cyclomatic",
                [vec!["def cyclomatic(a):".into()], n(5, |i| format!("    if a{i}:\n        x()"))].concat(),
            ),
            (
                "nesting",
                lines(&[&[
                    "def nesting(a):",
                    "    if a:",
                    "        if b:",
                    "            if c:",
                    "                x()",
                ]]),
            ),
            ("bumpy-road", lines(&[&["def bumpy(a):"], &bump, &bump])),
            ("parameters", lines(&[&["def parameters(a, b, c):", "    return a"]])),
            ("conditional", lines(&[&["def conditional(a):", "    if a and b and c:", "        x()"]])),
        ],
    );
}

#[test]
fn julia_one_rule_at_a_time() {
    let bump = ["    if a", "        if b", "            x()", "        end", "    end"];
    check(
        "src/h.jl",
        vec![
            ("clean", lines(&[&["function clean(a)", "    if a", "        x()", "    end", "    a", "end"]])),
            (
                "cyclomatic",
                [vec!["function cyclomatic(a)".into()], n(5, |i| format!("    a{i} && x()")), vec!["end".into()]]
                    .concat(),
            ),
            (
                "nesting",
                lines(&[&[
                    "function nesting(a)",
                    "    if a",
                    "        if b",
                    "            if c",
                    "                x()",
                    "            end",
                    "        end",
                    "    end",
                    "end",
                ]]),
            ),
            ("bumpy-road", lines(&[&["function bumpy(a)"], &bump, &bump, &["end"]])),
            ("parameters", lines(&[&["function parameters(a, b, c)", "    a", "end"]])),
            (
                "conditional",
                lines(&[&["function conditional(a)", "    if a && b && c", "        x()", "    end", "end"]]),
            ),
        ],
    );
}

#[test]
fn julia_a_method_extending_another_modules_function_keeps_its_arity_a_function_of_its_own_does_not() {
    // #119: Logging's interface sets the nine; the method cannot cut them.
    let extends = lines(&[&[
        "import Logging",
        "function Logging.handle_message(l::MyLogger, level, message, _mod, group, id, file, line; kwargs...)",
        "    nothing",
        "end",
        "Base.show(io, x, y) = print(io, x)",
    ]]);
    assert_eq!(rules_of("src/log.jl", &extends), Vec::<String>::new());
    let own = lines(&[&["function handle_message(l, level, message, _mod, group)", "    nothing", "end"]]);
    assert_eq!(rules_of("src/log.jl", &own), ["parameters"]);
}
