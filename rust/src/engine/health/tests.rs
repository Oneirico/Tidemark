// The health score (#59): a function under every limit scores 10, one over a
// limit is explained by that rule alone, a worse measure never scores higher,
// and nothing about it is a finding or touches the gate (that last in tests/cli.rs).
use std::collections::BTreeMap;
use std::path::PathBuf;

use serde_json::{Value, json};

use super::*;
use crate::engine::run::{RunOptions, run_checks};

pub(super) struct Repo(pub(super) PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub(super) fn repo(config: &Value, files: &[(&str, String)]) -> Repo {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let root = std::env::temp_dir().join(format!("tidemark-health-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join(".tidemark")).unwrap();
    std::fs::write(root.join(".tidemark/config.json"), config.to_string()).unwrap();
    for (rel, body) in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    }
    Repo(root)
}

// Tight limits keep the planted functions a few lines long.
fn limits() -> Value {
    json!({ "maxComplexity": 5, "maxNesting": 2, "maxBumps": 1, "bumpDepth": 2, "maxParameters": 2, "maxConditionOperators": 1 })
}

fn config() -> Value {
    json!({ "checks": { "complexity": limits(), "size": { "maxFunctionLines": 12 } } })
}

fn health(files: &[(&str, String)], config: &Value) -> Health {
    let r = repo(config, files);
    let options = RunOptions { only: Some(vec!["complexity".to_owned()]), ..RunOptions::default() };
    run_checks(&r.0, &options).unwrap().health.unwrap()
}

fn scored(files: &[(&str, String)], config: &Value) -> BTreeMap<String, FunctionHealth> {
    let h = health(files, config);
    h.files.into_iter().flat_map(|f| f.functions).map(|f| (f.key.clone(), f)).collect()
}

fn n(k: usize, line: impl Fn(usize) -> String) -> Vec<String> {
    (0..k).map(line).collect()
}

fn s(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|l| (*l).to_owned()).collect()
}

/// `[(rule, lines)]`, `clean` first: a clean function, then one over each limit in turn.
fn cases(lang: &str) -> Vec<(&'static str, Vec<String>)> {
    let cat = |head: &[&str], body: Vec<String>, tail: &[&str]| [s(head), body, s(tail)].concat();
    match lang {
        "ts" => vec![
            ("clean", s(&["function clean(a) {", "  if (a) x();", "  return a;", "}"])),
            ("cyclomatic", cat(&["function cyclomatic(a) {"], n(5, |i| format!("  if (a{i}) x();")), &["}"])),
            (
                "nesting",
                s(&[
                    "function nesting(a) {",
                    "  if (a) {",
                    "    if (b) {",
                    "      if (c) {",
                    "        x();",
                    "      }",
                    "    }",
                    "  }",
                    "}",
                ]),
            ),
            (
                "bumpy-road",
                cat(
                    &["function bumpy(a) {"],
                    n(2, |_| "  if (a) {\n    if (b) {\n      x();\n    }\n  }".to_owned()),
                    &["}"],
                ),
            ),
            ("parameters", s(&["function parameters(a, b, c) {", "  return a;", "}"])),
            ("conditional", s(&["function conditional(a) {", "  if (a && b && c) x();", "}"])),
            ("function", cat(&["function long(a) {"], n(12, |i| format!("  x{i}();")), &["}"])),
        ],
        "py" => vec![
            ("clean", s(&["def clean(a):", "    if a:", "        x()", "    return a"])),
            ("cyclomatic", cat(&["def cyclomatic(a):"], n(5, |i| format!("    if a{i}:\n        x()")), &[])),
            (
                "nesting",
                s(&["def nesting(a):", "    if a:", "        if b:", "            if c:", "                x()"]),
            ),
            (
                "bumpy-road",
                cat(&["def bumpy(a):"], n(2, |_| "    if a:\n        if b:\n            x()\n    y()".to_owned()), &[]),
            ),
            ("parameters", s(&["def parameters(a, b, c):", "    return a"])),
            ("conditional", s(&["def conditional(a):", "    if a and b and c:", "        x()"])),
            ("function", cat(&["def long(a):"], n(12, |i| format!("    x{i}()")), &[])),
        ],
        _ => vec![
            ("clean", s(&["function clean(a)", "    if a", "        x()", "    end", "    a", "end"])),
            ("cyclomatic", cat(&["function cyclomatic(a)"], n(5, |i| format!("    a{i} && x()")), &["end"])),
            (
                "nesting",
                s(&[
                    "function nesting(a)",
                    "    if a",
                    "        if b",
                    "            if c",
                    "                x()",
                    "            end",
                    "        end",
                    "    end",
                    "end",
                ]),
            ),
            (
                "bumpy-road",
                cat(
                    &["function bumpy(a)"],
                    n(2, |_| "    if a\n        if b\n            x()\n        end\n    end".to_owned()),
                    &["end"],
                ),
            ),
            ("parameters", s(&["function parameters(a, b, c)", "    a", "end"])),
            ("conditional", s(&["function conditional(a)", "    if a && b && c", "        x()", "    end", "end"])),
            ("function", cat(&["function long(a)"], n(12, |i| format!("    x{i}()")), &["end"])),
        ],
    }
}

#[test]
fn under_every_limit_scores_10_and_over_one_that_rule_is_the_only_deduction() {
    for (path, lang) in [("src/h.ts", "ts"), ("src/h.py", "py"), ("src/h.jl", "jl")] {
        for (rule, lines) in cases(lang) {
            let fns: Vec<FunctionHealth> =
                scored(&[(path, lines.join("\n") + "\n")], &config()).into_values().collect();
            assert_eq!(fns.len(), 1, "{path} {rule}: one function");
            let fun = &fns[0];
            if rule == "clean" {
                assert_eq!((fun.score, fun.deductions.len()), (10.0, 0), "{path}: {:?}", fun.measures);
                continue;
            }
            assert!(fun.score < 10.0, "{path} {rule} scores below 10");
            let rules: Vec<&str> = fun.deductions.iter().map(|d| d.rule).collect();
            assert_eq!(rules, [rule], "{path} {rule}: {:?}", fun.measures);
        }
    }
}

fn rule_limits() -> Limits {
    let all = [
        ("cyclomatic", 5),
        ("nesting", 2),
        ("bumpy-road", 1),
        ("function", 12),
        ("parameters", 2),
        ("conditional", 1),
        ("duplication", 80),
    ];
    Limits(all.to_vec())
}

fn with(m: Measures, k: usize, v: u64) -> Measures {
    let mut m = m;
    let all =
        [&mut m.complexity, &mut m.nesting, &mut m.bumps, &mut m.params, &mut m.condition_operators, &mut m.lines];
    *all.into_iter().chain([&mut m.duplicated]).nth(k).unwrap() = v;
    m
}

fn get(m: &Measures, k: usize) -> u64 {
    [m.complexity, m.nesting, m.bumps, m.params, m.condition_operators, m.lines, m.duplicated][k]
}

#[test]
fn monotonic_making_any_measure_worse_never_raises_the_score() {
    let limits =
        Measures { complexity: 5, nesting: 2, bumps: 1, params: 2, condition_operators: 1, lines: 12, duplicated: 80 };
    let mut seed: u64 = 59;
    let mut rand = |k: u64| {
        seed = (seed.wrapping_mul(1_103_515_245).wrapping_add(12345)) % (1 << 31);
        seed % k
    };
    for _ in 0..200 {
        let base = (0..7).fold(Measures::default(), |m, k| with(m, k, rand(get(&limits, k) * 4)));
        for k in 0..7 {
            let mut prev = score(&base, &rule_limits()).0;
            for v in get(&base, k) + 1..get(&base, k) + 60 {
                let s = score(&with(base, k, v), &rule_limits()).0;
                assert!(s <= prev && s >= 1.0, "{k}={v}: {s} after {prev}");
                prev = s;
            }
        }
    }
}

#[test]
fn complexity_116_scores_near_the_floor_and_the_deductions_add_up_to_what_was_lost() {
    let m =
        Measures { complexity: 116, nesting: 3, bumps: 1, params: 2, condition_operators: 2, lines: 70, duplicated: 0 };
    let defaults = Limits(vec![
        ("cyclomatic", 15),
        ("nesting", 4),
        ("bumpy-road", 1),
        ("function", 80),
        ("parameters", 5),
        ("conditional", 2),
    ]);
    let (s, deductions) = score(&m, &defaults);
    assert!(s <= 2.5, "scored {s}");
    let got: Vec<(&str, u64, u64)> = deductions.iter().map(|d| (d.rule, d.measure, d.limit)).collect();
    assert_eq!(got, [("cyclomatic", 116, 15)]);
    assert!((10.0 - s - deductions[0].points).abs() < 0.1);
    // docs/health.md's worked examples: 21 against 15 scores 7.0, 30 scores 6.
    let at = |c| score(&Measures { complexity: c, ..m }, &defaults).0;
    assert_eq!((at(21), at(30), at(116)), (7.0, 6.0, 2.1));
}

#[test]
fn moving_a_function_down_the_file_leaves_its_key_and_score_unchanged() {
    let tangled = [s(&["function tangled(a, b, c) {"]), n(7, |i| format!("  if (a{i}) x();")), s(&["}"])].concat();
    let other = s(&["function other(a) {", "  return a;", "}"]);
    let before = &scored(&[("src/m.ts", [tangled.clone(), other.clone()].concat().join("\n"))], &config())["tangled"];
    let moved = [other, s(&["", ""]), tangled].concat().join("\n");
    let after = &scored(&[("src/m.ts", moved)], &config())["tangled"];
    assert_eq!(after.key, before.key);
    assert_eq!(after.score, before.score);
    assert_eq!(after.deductions, before.deductions);
    assert_ne!(after.line, before.line);
}

#[test]
fn a_nested_function_is_scored_on_its_own_and_its_branches_are_not_the_outer_ones() {
    let src = [
        s(&["function outer(a) {", "  function inner(b) {"]),
        n(6, |i| format!("    if (b{i}) x();")),
        s(&["  }", "  return inner(a);", "}"]),
    ]
    .concat();
    let fns = scored(&[("src/n.ts", src.join("\n"))], &config());
    assert_eq!(fns["outer"].measures.complexity, 1);
    assert_eq!(fns["outer"].score, 10.0);
    assert_eq!(fns["inner"].measures.complexity, 7);
    assert_eq!(fns["inner"].deductions.iter().map(|d| d.rule).collect::<Vec<_>>(), ["cyclomatic"]);
}

#[test]
fn a_relaxed_limit_relaxes_the_score_and_per_file_the_minimum_and_the_line_weighted_mean() {
    let body = [
        s(&["function wide(a, b, c) {", "  return a;", "}", "function ok(a) {"]),
        n(5, |i| format!("  x{i}();")),
        s(&["}"]),
    ];
    let files = [("src/w.ts", body.concat().join("\n"))];
    let h = health(&files, &config());
    let file = &h.files[0];
    let wide = file.functions.iter().find(|f| f.key == "wide").unwrap();
    assert_eq!(file.min, wide.score);
    // wide is 3 code lines, ok is 7: the mean leans to ok's 10.
    assert_eq!(file.mean, round((wide.score * 3.0 + 10.0 * 7.0) / 10.0, 2));
    assert_eq!(h.mean, file.mean);
    assert_eq!(h.model, MODEL);
    assert_eq!(h.limits.get("parameters"), Some(2));
    let mut relaxed = limits();
    relaxed["maxParameters"] = json!(3);
    let relaxed = health(&files, &json!({ "checks": { "complexity": relaxed } }));
    assert_eq!(relaxed.files[0].min, 10.0);
}

#[test]
fn a_check_that_is_off_has_no_limit_and_nothing_measured_is_no_health() {
    let files =
        [("src/l.ts", [s(&["function long(a) {"]), n(90, |i| format!("  x{i}();")), s(&["}"])].concat().join("\n"))];
    let h = health(&files, &json!({ "checks": { "size": false } }));
    assert_eq!(h.limits.get("function"), None);
    assert_eq!(h.files[0].functions[0].score, 10.0);
    let r = repo(&json!({}), &files);
    let off = RunOptions { only: Some(vec!["size".to_owned()]), ..RunOptions::default() };
    assert!(run_checks(&r.0, &off).unwrap().health.is_none());
}

#[test]
fn json_names_the_fields_as_the_javascript_did_and_whole_numbers_are_integers() {
    let files = [("src/w.ts", s(&["function wide(a, b, c) {", "  return a;", "}"]).join("\n"))];
    let text = serde_json::to_string(&health(&files, &config())).unwrap();
    // In the model's order, as the JavaScript wrote them.
    let want = r#""limits":{"cyclomatic":5,"nesting":2,"bumpy-road":1,"function":12,"parameters":2,"conditional":1,"duplication":80}"#;
    assert!(text.contains(want), "{text}");
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["model"], "tidemark/health@2");
    let f = &v["files"][0]["functions"][0];
    assert_eq!(
        f["measures"],
        json!({ "complexity": 1, "nesting": 0, "bumps": 0, "params": 3, "conditionOperators": 0, "lines": 3, "duplicated": 0 })
    );
    assert_eq!(f["deductions"], json!([{ "rule": "parameters", "measure": 3, "limit": 2, "points": 1.58 }]));
    assert_eq!(f["score"].to_string(), "8.4");
    let clean =
        serde_json::to_value(health(&[("src/c.ts", "function c(a) {\n  return a;\n}\n".to_owned())], &config()))
            .unwrap();
    assert_eq!((clean["mean"].to_string(), clean["files"][0]["min"].to_string()), ("10".to_owned(), "10".to_owned()));
}
