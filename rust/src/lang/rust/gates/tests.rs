use std::time::Duration;

use tree_sitter::Tree;

use super::{ASSIGNMENTS, LOOPS, SITES, assertion, callee, held, negated, read, value};
use crate::lang::gates::{Value, descendants};
use crate::lang::{RUST, captures, compile, parse, text_of};

fn tree(text: &str) -> Tree {
    let parsed = parse(&RUST, "a.rs", text, Duration::from_secs(5));
    assert!(parsed.issues.is_empty(), "{:?}", parsed.issues);
    parsed.tree.unwrap()
}

#[test]
fn every_query_compiles_on_the_rust_grammar() {
    for q in [ASSIGNMENTS, SITES, LOOPS] {
        assert_eq!(compile(&RUST, "a.rs", q), Ok(()), "{q}");
    }
}

/// What the expression `expr`, the value of a `let`, reads as.
fn value_of(expr: &str) -> String {
    let text = format!("fn f() {{ let v = {expr}; }}");
    let t = tree(&text);
    let node = descendants(t.root_node()).into_iter().find(|n| n.kind() == "let_declaration").unwrap();
    match value(node.child_by_field_name("value").unwrap(), &text) {
        Value::Env(v) => format!("env {v}"),
        Value::Unset(v) => format!("unset {v}"),
        Value::Name(n) => format!("name {n}"),
        Value::Not(_) => "not".into(),
        Value::And(..) => "and".into(),
        Value::Or(..) => "or".into(),
        Value::Missing(_) => "missing".into(),
        Value::Same(_) => "same".into(),
        Value::Derived(_) => "derived".into(),
        Value::Join(..) => "join".into(),
        Value::Falsy => "falsy".into(),
        _ => "other".into(),
    }
}

#[test]
fn values_read_the_environment_and_what_holds_when_it_is_unset() {
    assert_eq!(value_of("std::env::var(\"DB\")"), "env DB");
    assert_eq!(value_of("env::var_os(\"DB\")"), "env DB");
    assert_eq!(value_of("option_env!(\"DB\")"), "env DB");
    assert_eq!(value_of("env::var(\"DB\").is_err()"), "missing");
    assert_eq!(value_of("env::var(\"DB\").is_ok()"), "same");
    assert_eq!(value_of("!ready"), "not");
    assert_eq!(value_of("a && b"), "and");
    assert_eq!(value_of("a == None"), "missing");
    assert_eq!(value_of("src.lines()"), "derived");
    assert_eq!(value_of("db"), "name db");
    assert_eq!(value_of("false"), "falsy");
}

#[test]
fn a_variable_read_by_another_name_or_through_config_is_not_the_environment() {
    assert_eq!(value_of("config::var(\"DB\")"), "other");
    assert_eq!(value_of("env::args()"), "other");
    assert_eq!(value_of("env::var(name)"), "other");
}

/// Each gate's condition as written, and the tests it holds back.
fn gates(text: &str) -> Vec<(String, usize)> {
    let t = tree(text);
    captures(&RUST, "a.rs", &t, text, SITES)
        .iter()
        .filter_map(|m| m.get("cond"))
        .map(|c| (text_of(&c, text).lines().next().unwrap_or("").to_owned(), held(c, text)))
        .collect()
}

#[test]
fn an_early_return_and_a_bare_ignore_gate_the_test_they_are_in() {
    let text = "#[test]\nfn a() {\n    if std::env::var(\"DB\").is_err() {\n        eprintln!(\"skipped\");\n        return;\n    }\n}\n\
                #[test]\nfn b() {\n    let Ok(url) = env::var(\"URL\") else { return };\n}\n\
                #[test]\n#[ignore]\nfn c() {}\n";
    assert_eq!(
        gates(text),
        [
            ("std::env::var(\"DB\").is_err()".to_owned(), 1),
            ("let Ok(url) = env::var(\"URL\") else { return };".to_owned(), 1),
            ("#[ignore]".to_owned(), 1),
        ]
    );
}

#[test]
fn an_ignore_with_its_reason_and_a_return_that_is_not_last_are_no_gate() {
    let text = "#[test]\n#[ignore = \"needs network\"]\nfn a() {}\n\
                #[test]\nfn b() {\n    if env::var(\"X\").is_err() { return; panic!() }\n}\n";
    assert!(gates(text).is_empty(), "{:?}", gates(text));
}

#[test]
fn a_helper_that_returns_early_holds_back_no_test() {
    let text = "fn url() -> Option<String> {\n    if env::var(\"URL\").is_err() { return None; }\n    Some(String::new())\n}\n";
    assert_eq!(gates(text), [("env::var(\"URL\").is_err()".to_owned(), 0)]);
}

#[test]
fn a_bare_ignore_reads_as_waiting_for_the_ignored_flag() {
    let text = "#[test]\n#[ignore]\nfn a() {}\n";
    let t = tree(text);
    let item = descendants(t.root_node()).into_iter().filter(|n| n.kind() == "attribute_item").nth(1).unwrap();
    assert!(matches!(value(item, text), Value::Unset("--ignored")));
}

/// Each read in `text`, as `name` and whether qualified.
fn reads(text: &str) -> Vec<String> {
    let t = tree(text);
    descendants(t.root_node())
        .into_iter()
        .filter_map(|n| callee(n, text))
        .filter(read)
        .map(|c| format!("{}{}", if c.qualified { "." } else { "" }, c.name))
        .collect()
}

#[test]
fn files_are_read_at_build_time_and_at_run_time_inside_macros_too() {
    let text = "const A: &str = include_str!(\"a.rs\");\nfn f() {\n    let b = std::fs::read_to_string(\"b.rs\");\n\
                let c = fs::read(\"c.rs\");\n    assert!(include_bytes!(\"d.rs\").len() > 0);\n}\n";
    assert_eq!(reads(text), ["include_str", ".read_to_string", ".read", "include_bytes"]);
}

#[test]
fn a_bare_read_and_a_parse_are_no_read() {
    let text = "fn f() { read(\"a.rs\"); parse(\"b.rs\"); x.lines(); }\n";
    assert!(reads(text).is_empty(), "{:?}", reads(text));
}

/// Each assertion in `text`, and whether it bans.
fn assertions(text: &str) -> Vec<(String, bool)> {
    let t = tree(text);
    descendants(t.root_node())
        .into_iter()
        .filter(|n| assertion(*n, text))
        .map(|n| (text_of(&n, text).to_owned(), negated(n, text)))
        .collect()
}

#[test]
fn assertions_that_ban_are_told_from_those_that_require() {
    let text = "fn f() {\n    assert!(src.contains(\"a\"));\n    assert!(!src.contains(\"b\"));\n\
                assert_eq!(src.contains(\"c\"), false);\n    assert!(a != b);\n\
                pretty_assertions::assert_eq!(include_str!(\"x.rs\"), y);\n    println!(\"{}\", !a);\n}\n";
    assert_eq!(
        assertions(text),
        [
            ("assert!(src.contains(\"a\"))".to_owned(), false),
            ("assert!(!src.contains(\"b\"))".to_owned(), true),
            ("assert_eq!(src.contains(\"c\"), false)".to_owned(), true),
            ("assert!(a != b)".to_owned(), false),
            ("pretty_assertions::assert_eq!(include_str!(\"x.rs\"), y)".to_owned(), false),
        ]
    );
}
