//! `coverage/padded` (#106) end to end: a layer's per-test coverage, joined
//! with `test-assertions`' reading of the tests it names.
use serde_json::json;

use super::tests::{Repo, found, row};
use crate::report::{Mark, View, text};

// add: run by an asserting test and by one that asserts nothing. scale: only
// by the one that asserts nothing. idle: only its `def` line ran under a test
// (the module loaded then), so no test ran it.
const CALC: &str =
    "def add(a, b):\n    return a + b\n\n\ndef scale(a):\n    return a * 2\n\n\ndef idle():\n    return 0\n";
const TESTS: &str = "from src.calc import add, scale\n\n\ndef test_add():\n    assert add(1, 2) == 3\n\n\n\
def test_add_runs():\n    add(1, 2)\n\n\ndef test_scale_runs():\n    scale(1)\n";
const CONFIG: &str = r#"{"coverage": {"layers": {
  "unit": {"lcov": "coverage/unit.info", "tests": {"contexts": "coverage/unit.json"}},
  "e2e": {"lcov": "coverage/e2e.info", "endToEnd": true}
}}}"#;

fn contexts() -> serde_json::Value {
    let t = |name: &str| format!("tests/test_calc.py::{name}|run");
    json!({"meta": {"version": "7.6.1", "show_contexts": true}, "files": {"src/calc.py": {
        "executed_lines": [1, 2, 5, 6, 9],
        "contexts": {"1": [""], "2": [t("test_add"), t("test_add_runs")], "5": [""], "6": [t("test_scale_runs")],
                     "9": [t("test_add_runs")]}
    }}})
}

fn python() -> Repo {
    Repo::new(&[
        (".tidemark/config.json", CONFIG),
        ("src/calc.py", CALC),
        ("tests/test_calc.py", TESTS),
        ("coverage/unit.info", "SF:src/calc.py\nDA:1,1\nDA:2,2\nDA:5,1\nDA:6,1\nDA:9,1\nDA:10,0\nend_of_record\n"),
        ("coverage/unit.json", &contexts().to_string()),
        ("coverage/e2e.info", "SF:src/calc.py\nDA:1,1\nDA:2,1\nend_of_record\n"),
    ])
}

#[test]
fn a_function_only_an_assertion_free_test_runs_is_padded_one_an_asserting_test_runs_is_not() {
    let run = python().run(true).unwrap();
    let padded: Vec<_> = found(&run).into_iter().filter(|(rule, ..)| rule == "padded").collect();
    assert_eq!(padded, [row("padded", "src/calc.py", "scale")]);
    let f = run.findings.iter().find(|f| f.rule == "padded").unwrap();
    assert_eq!(
        (f.line, f.message.as_str()),
        (5, "scale() is run only by tests that assert nothing about it: \"test_scale_runs\"")
    );
}

#[test]
fn a_layer_without_per_test_data_is_reported_unmeasured() {
    let run = python().run(true).unwrap();
    let shares = run.coverage.as_ref().unwrap();
    let v = serde_json::to_value(shares).unwrap();
    assert_eq!(
        v["layers"],
        json!([
            {"name": "e2e", "endToEnd": true, "perTest": false},
            {"name": "unit", "endToEnd": false, "perTest": true}
        ])
    );
    let view = View {
        root: "",
        commit: None,
        version: "",
        files: 0,
        findings: &[],
        ran: &[],
        waived: &Default::default(),
        shrunk: &[],
        gating: true,
        strict: false,
        mark: Mark::Baseline,
        changed: None,
        hotspots: None,
        hotspots_window: None,
        coupling: None,
        follows: None,
        records: None,
        health: None,
        coverage: Some(shares),
        inventory: None,
        report_only: &[],
        renamed: None,
    };
    assert!(text(&view).contains("coverage/padded unmeasured in e2e: no per-test coverage"), "{}", text(&view));
}

#[test]
fn an_unmeasured_layer_that_also_runs_the_function_may_check_it_so_it_is_no_finding() {
    let repo = python();
    repo.write("coverage/e2e.info", "SF:src/calc.py\nDA:5,1\nDA:6,1\nend_of_record\n");
    assert!(found(&repo.run(true).unwrap()).iter().all(|(rule, ..)| rule != "padded"));
}

// parse: run by a test that asserts. render: only by one that does not.
const APP: &str = "export function parse(x) {\n  return x + 1;\n}\nexport function render(x) {\n  return x * 2;\n}\n";
const APP_TEST: &str = "it(\"parses\", () => { expect(parse(1)).toBe(2); });\nit(\"renders\", () => { render(1); });\n";

fn v8_file(repo: &Repo, test: &str, ran: &str) -> String {
    let at = |s: &str| APP.find(s).unwrap();
    let range = |f: &str, end: usize, count: u32| {
        json!({"functionName": f, "ranges": [
        {"startOffset": at(&format!("function {f}")), "endOffset": end, "count": count}]})
    };
    let (p, r) = (u32::from(ran == "parse"), u32::from(ran == "render"));
    let url = format!("file://{}", repo.0.join("src/app.js").display());
    json!({"test": test, "result": [{"scriptId": "1", "url": url, "functions": [
        {"functionName": "", "ranges": [{"startOffset": 0, "endOffset": APP.len(), "count": 1}]},
        range("parse", at("export function render"), p),
        range("render", APP.len(), r),
    ]}, {"scriptId": "2", "url": "node:internal/main", "functions": []}]})
    .to_string()
}

fn node() -> Repo {
    let repo = Repo::new(&[
        (
            ".tidemark/config.json",
            r#"{"coverage": {"layers": {"unit": {"lcov": "cov/unit.info", "tests": {"v8": "cov/tests"}}}}}"#,
        ),
        ("src/app.js", APP),
        ("test/app.test.js", APP_TEST),
        ("cov/unit.info", "SF:src/app.js\nDA:2,1\nDA:5,1\nend_of_record\n"),
        ("cov/tests/README", "not coverage"),
    ]);
    repo.write("cov/tests/1.json", &v8_file(&repo, "test/app.test.js::parses", "parse"));
    repo.write("cov/tests/2.json", &v8_file(&repo, "test/app.test.js::renders", "render"));
    repo
}

#[test]
fn v8_files_one_per_test_find_the_same() {
    let run = node().run(true).unwrap();
    assert_eq!(found(&run), [row("padded", "src/app.js", "render")]);
    assert!(run.coverage.unwrap().layers.iter().all(|l| l.per_test));
}

#[test]
fn per_test_data_tidemark_cannot_use_is_an_error_not_a_pass() {
    let repo = python();
    let mut c = contexts();
    c["meta"]["show_contexts"] = json!(false);
    repo.write("coverage/unit.json", &c.to_string());
    assert!(repo.refused().contains("unit.json: written without --show-contexts"), "{}", repo.refused());
    repo.write("coverage/unit.json", &contexts().to_string().replace("test_calc.py::", "test_other.py::"));
    assert!(repo.refused().contains("names no test Tidemark reads"), "{}", repo.refused());
    let only_static = json!({"meta": {"show_contexts": true}, "files": {"src/calc.py": {"contexts": {"2": [""]}}}});
    repo.write("coverage/unit.json", &only_static.to_string());
    assert!(repo.refused().contains("ran under a test's name"), "{}", repo.refused());

    let repo = node();
    repo.write("cov/tests/2.json", r#"{"result": []}"#);
    assert!(repo.refused().contains("2.json: names no test"), "{}", repo.refused());
    for f in ["1.json", "2.json"] {
        std::fs::remove_file(repo.0.join("cov/tests").join(f)).unwrap();
    }
    assert!(repo.refused().contains("no .json file"), "{}", repo.refused());
}
