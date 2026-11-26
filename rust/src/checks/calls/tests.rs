use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::*;
use crate::checks::finding::Scope;
use crate::lang::pack_of;

fn file(rel: &str, text: &str) -> SourceFile {
    let is_test = rel.contains(".test.");
    SourceFile::new(PathBuf::from(rel), rel.to_owned(), pack_of(rel).unwrap(), is_test, Scope::Runtime, text.to_owned())
}

fn findings(settings: Value, files: &[(&str, &str)]) -> Vec<Finding> {
    let files: Vec<SourceFile> = files.iter().map(|(rel, text)| file(rel, text)).collect();
    let ctx = Ctx { root: Path::new("."), files: &files };
    let Value::Object(settings) = settings else { panic!("settings must be an object") };
    assert_eq!(Calls.validate(&settings), Ok(()));
    Calls
        .run(&ctx, &settings)
        .into_iter()
        .filter_map(|o| match o {
            Output::Finding(f) => Some(f),
            Output::Floor { .. } => None,
        })
        .collect()
}

fn at(fs: &[Finding]) -> Vec<String> {
    fs.iter().map(|f| format!("{}:{}", f.file, f.line)).collect()
}

fn fetch(languages: Option<&[&str]>) -> Value {
    let mut rule = json!({ "name": "outbound HTTP only through clients", "pattern": "\\bfetch\\(", "allowedIn": ["**/*Client.ts"] });
    if let Some(ls) = languages {
        rule["languages"] = json!(ls);
    }
    json!({ "rules": [rule] })
}

#[test]
fn a_call_outside_its_allowed_files_is_found_inside_them_in_a_comment_or_a_string_it_is_not() {
    let fs = findings(
        fetch(Some(&["javascript"])),
        &[
            ("src/routes/a.ts", "const r = await fetch(url);\n// fetch( in a comment\nconst s = \"fetch(\";\n"),
            ("src/lib/apiClient.ts", "export const get = (u) => fetch(u);\n"),
            ("src/b.py", "fetch(x)\n"),
            ("src/c.test.ts", "await fetch(url);\n"),
        ],
    );
    assert_eq!(at(&fs), vec!["src/routes/a.ts:1"]);
    let f = &fs[0];
    assert_eq!((f.check.as_str(), f.rule.as_str(), f.severity), ("calls", "outside-boundary", Severity::Medium));
    assert_eq!(f.key, "outbound HTTP only through clients|fetch(");
    assert_eq!(f.message, "fetch( — outbound HTTP only through clients");
}

#[test]
fn a_template_substitution_is_code_its_text_and_a_regex_are_not() {
    let text = "const a = `${fetch(u)}`;\nconst b = `fetch(${u})`;\nconst c = /fetch\\(/;\n/* fetch(\n fetch( */\n";
    assert_eq!(at(&findings(fetch(None), &[("src/a.js", text)])), vec!["src/a.js:1"]);
}

#[test]
fn every_language_is_read_from_its_own_tree() {
    let files = [
        ("a.py", "fetch(x)\ns = 'fetch('\nt = f\"{fetch(y)}\"\n\"\"\"\nfetch(\n\"\"\"\n# fetch(\n"),
        ("a.jl", "fetch(x)\ns = \"fetch(\"\nt = \"$(fetch(y))\"\n# fetch(\n"),
        ("a.sh", "fetch x\nfetch(){ :; }\necho 'fetch('\necho \"fetch(\"\ncat <<EOF\nfetch(\nEOF\n"),
    ];
    let fs = findings(fetch(None), &files);
    assert_eq!(at(&fs), vec!["a.py:1", "a.py:3", "a.jl:1", "a.jl:3", "a.sh:2"]);
}

#[test]
fn languages_severity_and_because_are_carried() {
    let settings = json!({ "rules": [{
        "pattern": "\\bos\\.environ\\b", "allowedIn": ["config.py"], "languages": ["python"],
        "severity": "high", "because": "config is read once",
    }]});
    let fs = findings(
        settings,
        &[("a.py", "x = os.environ['A']\n"), ("config.py", "os.environ\n"), ("a.ts", "os.environ;\n")],
    );
    assert_eq!(at(&fs), vec!["a.py:1"]);
    assert_eq!((fs[0].severity, fs[0].key.as_str()), (Severity::High, "rule 1|os.environ"));
    assert_eq!(fs[0].message, "os.environ — rule 1 (config is read once)");
}

#[test]
fn a_comparison_with_a_literal_keeps_its_quotes_so_a_rule_can_see_one() {
    // Tidemark's own rule (only a language pack knows a language): the string's
    // contents are blanked, but its quote marks are code.
    let settings = json!({ "rules": [{
        "name": "only a pack knows a language", "pattern": "\\blang\\s*[!=]==?\\s*[\"'`]", "allowedIn": ["src/lang/**"],
    }]});
    let files = [
        ("src/checks/a.js", "if (file.lang === \"js\") {}\nif (file.lang === other) {}\n"),
        ("src/lang/b.js", "if (file.lang === \"js\") {}\n"),
    ];
    let fs = findings(settings, &files);
    assert_eq!(at(&fs), vec!["src/checks/a.js:1"]);
    assert_eq!(fs[0].key, "only a pack knows a language|lang === \"");
}

#[test]
fn every_match_on_a_line_is_a_finding() {
    let fs = findings(fetch(None), &[("a.ts", "fetch(a); fetch(b);\n")]);
    assert_eq!(at(&fs), vec!["a.ts:1", "a.ts:1"]);
}

#[test]
fn settings_are_refused_by_name() {
    let refused = |v: Value| {
        let Value::Object(s) = v else { panic!() };
        Calls.validate(&s).unwrap_err()
    };
    assert_eq!(refused(json!({ "rules": [{ "allowedIn": ["a"] }] })), "rules[0].pattern: is required");
    assert_eq!(
        refused(json!({ "rules": [{ "pattern": "x", "allowedIn": ["a"], "languages": ["js"] }] })),
        "rules[0].languages[0]: must be one of javascript, python, julia, shell"
    );
    assert_eq!(
        refused(json!({ "rules": [{ "pattern": "x", "allowedIn": ["a"], "severity": "critical" }] })),
        "rules[0].severity: must be one of \"high\", \"medium\", \"low\""
    );
    assert_eq!(refused(json!({ "rules": [{ "pattern": "(", "allowedIn": "a" }] })).lines().count(), 2);
    assert!(
        refused(json!({ "rules": [{ "pattern": "(?<!x)y", "allowedIn": ["a"] }] }))
            .starts_with("rules[0].pattern: not a pattern")
    );
}
