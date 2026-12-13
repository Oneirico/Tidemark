// A function's owner (#69) rides beside its key: the JSON's health entry says
// it, and no finding's key — the baseline's — changes for it.
use std::collections::BTreeSet;

use serde_json::{Value, json};

use super::tests::repo;
use crate::engine::run::{RunOptions, run_checks};

/// Two same-named methods on different owners, and a free function, per pack;
/// each is long and branchy enough for `size` and `complexity` to key it.
fn files() -> Vec<(&'static str, String)> {
    let py_method = "    def setup(self, a, b, c):\n        if a and b and c:\n            return 1\n        if b:\n            return 2\n        return 3\n";
    let ts_method =
        "  setup(a, b, c) {\n    if (a && b && c) { return 1; }\n    if (b) { return 2; }\n    return 3;\n  }\n";
    let rs_body = "(&self, a: u8, b: u8, c: u8) -> u8 {\n        if a > 0 && b > 0 && c > 0 { return 1; }\n        if b > 0 { return 2; }\n        3\n    }\n";
    let go_body = "Setup(a, b, c int) int {\n\tif a > 0 && b > 0 && c > 0 {\n\t\treturn 1\n\t}\n\tif b > 0 {\n\t\treturn 2\n\t}\n\treturn 3\n}\n";
    vec![
        (
            "src/a.py",
            format!("class Handler:\n{py_method}\n\nclass Client:\n{py_method}\n\ndef free():\n    return 0\n"),
        ),
        (
            "src/a.ts",
            format!(
                "export class Handler {{\n{ts_method}}}\nexport class Client {{\n{ts_method}}}\nexport function free() {{ return 0; }}\n"
            ),
        ),
        (
            "src/a.rs",
            format!(
                "pub struct Handler;\npub struct Client;\nimpl Handler {{\n    pub fn setup{rs_body}}}\nimpl Client {{\n    pub fn setup{rs_body}}}\n"
            ),
        ),
        (
            "src/a.go",
            format!(
                "package a\n\ntype Handler struct{{}}\ntype Client struct{{}}\n\nfunc (h *Handler) {go_body}\nfunc (c Client) {go_body}\n"
            ),
        ),
    ]
}

fn config() -> Value {
    json!({ "checks": {
        "complexity": { "maxComplexity": 2, "maxParameters": 2, "maxConditionOperators": 1 },
        "size": { "maxFunctionLines": 3 },
        "duplication": { "minTokens": 10 },
    } })
}

// Every finding's key on the fixture, as it was before owners: the bare name
// (Rust's and Go's carry their type, as they always have).
const KEYS: &[&str] = &[
    "complexity|conditional|src/a.go|Client.Setup",
    "complexity|conditional|src/a.go|Handler.Setup",
    "complexity|conditional|src/a.py|setup",
    "complexity|conditional|src/a.rs|Client::setup",
    "complexity|conditional|src/a.rs|Handler::setup",
    "complexity|conditional|src/a.ts|setup",
    "complexity|cyclomatic|src/a.go|Client.Setup",
    "complexity|cyclomatic|src/a.go|Handler.Setup",
    "complexity|cyclomatic|src/a.py|setup",
    "complexity|cyclomatic|src/a.rs|Client::setup",
    "complexity|cyclomatic|src/a.rs|Handler::setup",
    "complexity|cyclomatic|src/a.ts|setup",
    "complexity|parameters|src/a.go|Client.Setup",
    "complexity|parameters|src/a.go|Handler.Setup",
    "complexity|parameters|src/a.py|setup",
    "complexity|parameters|src/a.rs|Client::setup",
    "complexity|parameters|src/a.rs|Handler::setup",
    "complexity|parameters|src/a.ts|setup",
    "duplication|copied|src/a.go|Client.Setup copies src/a.go:Handler.Setup #9813a8acf9daf915",
    "duplication|copied|src/a.py|setup copies src/a.py:setup #76cb057bf0fa56a9",
    "duplication|copied|src/a.rs|Client::setup copies src/a.rs:Handler::setup #d67a9b6e741ad725",
    "duplication|copied|src/a.ts|setup copies src/a.ts:setup #173c2ab648e5197d",
    "size|function|src/a.go|Client.Setup",
    "size|function|src/a.go|Handler.Setup",
    "size|function|src/a.py|setup",
    "size|function|src/a.rs|Client::setup",
    "size|function|src/a.rs|Handler::setup",
    "size|function|src/a.ts|setup",
    "stubs|empty-body|src/a.py|free",
];

#[test]
fn no_finding_key_changes_for_an_owner() {
    let r = repo(&config(), &files());
    let result = run_checks(&r.0, &RunOptions::default()).unwrap();
    let keys: BTreeSet<String> =
        result.findings.iter().map(|f| format!("{}|{}|{}|{}", f.check, f.rule, f.file, f.key)).collect();
    assert_eq!(keys, KEYS.iter().map(|k| (*k).to_owned()).collect::<BTreeSet<_>>());
}

#[test]
fn a_health_entry_carries_its_owner_and_a_free_function_none() {
    let r = repo(&config(), &files());
    let options = RunOptions { only: Some(vec!["complexity".to_owned()]), ..RunOptions::default() };
    let health = run_checks(&r.0, &options).unwrap().health.unwrap();
    let json = serde_json::to_value(&health).unwrap();
    let entries = |file: &str| -> Vec<(String, Option<String>)> {
        let files = json["files"].as_array().unwrap();
        let at = files.iter().find(|f| f["file"] == file).unwrap();
        at["functions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| (f["key"].as_str().unwrap().to_owned(), f.get("owner").map(|o| o.as_str().unwrap().to_owned())))
            .collect()
    };
    let e = |k: &str, o: Option<&str>| (k.to_owned(), o.map(str::to_owned));
    assert_eq!(entries("src/a.py"), vec![e("setup", Some("Handler")), e("setup", Some("Client")), e("free", None)]);
    assert_eq!(entries("src/a.ts"), vec![e("setup", Some("Handler")), e("setup", Some("Client")), e("free", None)]);
    assert_eq!(entries("src/a.rs"), vec![e("Handler::setup", Some("Handler")), e("Client::setup", Some("Client"))]);
    assert_eq!(entries("src/a.go"), vec![e("Handler.Setup", Some("Handler")), e("Client.Setup", Some("Client"))]);
    // Absent, not null: a free function's entry is as it was.
    let py = json["files"].as_array().unwrap().iter().find(|f| f["file"] == "src/a.py").unwrap();
    assert!(py["functions"][2].as_object().unwrap().get("owner").is_none());
}
