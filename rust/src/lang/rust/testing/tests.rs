use std::time::Duration;

use regex::Regex;
use tree_sitter::Tree;

use super::{ASSERTS, CALLEE, EQUALITY, MISSING, SLEEPS, TRIVIAL, WRITE};
use crate::lang::testing::{guarded_write, tests_of};
use crate::lang::{RUST, captures, compile, parse, text_of};

fn tree(text: &str) -> Tree {
    let parsed = parse(&RUST, "a.rs", text, Duration::from_secs(5));
    assert!(parsed.issues.is_empty(), "{:?}", parsed.issues);
    parsed.tree.unwrap()
}

/// Each test's name, and whether it has a body to judge.
fn tests(text: &str) -> Vec<(String, bool)> {
    let t = tree(text);
    tests_of(&RUST, &t, text).into_iter().map(|t| (t.name.unwrap(), t.body.is_some())).collect()
}

fn names(text: &str) -> Vec<String> {
    tests(text).into_iter().map(|(n, _)| n).collect()
}

/// What each match of `query` captured as `names`, as text.
fn found(query: &'static str, names: &[&str], text: &str) -> Vec<Vec<String>> {
    let t = tree(text);
    captures(&RUST, "a.rs", &t, text, query)
        .iter()
        .map(|m| names.iter().map(|n| m.get(n).map_or("", |c| text_of(&c, text)).to_owned()).collect())
        .collect()
}

#[test]
fn every_query_compiles_on_the_rust_grammar() {
    for q in [ASSERTS, EQUALITY, MISSING, WRITE, SLEEPS] {
        assert_eq!(compile(&RUST, "a.rs", q), Ok(()), "{q}");
    }
}

#[test]
fn a_fn_under_a_test_attribute_is_a_test_named_by_its_modules() {
    let text = "#[test]\nfn top() {}\n\n#[cfg(test)]\nmod tests {\n    use super::*;\n\n    /// Why.\n    #[test]\n    #[ignore = \"slow\"]\n    fn plain() {}\n\n    #[tokio::test]\n    async fn on_tokio() {}\n\n    #[test_case(1 ; \"one\")]\n    #[test_case(2 ; \"two\")]\n    fn cases(n: u8) {}\n\n    #[rstest]\n    fn fixture(#[values(1, 2)] n: u8) {}\n\n    mod inner {\n        #[::core::prelude::v1::test]\n        fn deep() {}\n    }\n}\n";
    assert_eq!(
        names(text),
        ["top", "tests::plain", "tests::on_tokio", "tests::cases", "tests::fixture", "tests::inner::deep"]
    );
}

#[test]
fn a_fn_named_test_without_the_attribute_or_a_quoted_one_is_not_a_test() {
    let text = "fn test_helper() {}\n\n#[cfg(test)]\nfn test_gated() {}\n\n#[inline]\nfn test_inlined() {}\n\nconst S: &str = \"#[test] fn quoted() {}\";\n// #[test]\nfn commented() {}\n\n/* #[test] */\nfn blocked() {}\n\nfn outer() {\n    #[test]\n    fn nested() {}\n}\n\nimpl A {\n    #[test]\n    fn method() {}\n}\n";
    assert!(names(text).is_empty(), "{:?}", names(text));
}

#[test]
fn should_panic_asserts_by_its_attribute_and_ignore_is_still_judged() {
    let text = "#[test]\n#[should_panic(expected = \"empty\")]\nfn panics() { parse(\"\"); }\n\n#[test]\n#[ignore]\nfn slow() { run(); }\n";
    assert_eq!(tests(text), [("panics".to_owned(), false), ("slow".to_owned(), true)]);
}

#[test]
fn the_assert_family_and_panic_assert_and_unwrap_does_not() {
    let callee = Regex::new(CALLEE).unwrap();
    let text = "fn t() {\n    assert!(a);\n    assert_eq!(a, b);\n    assert_ne!(a, b);\n    debug_assert_eq!(a, b);\n    assert!(matches!(x, Some(_)));\n    pretty_assertions::assert_eq!(a, b);\n    insta::assert_snapshot!(out);\n    cmd.assert().success();\n    panic!(\"no\");\n    std::unreachable!();\n    x.unwrap();\n    y.expect(\"y\");\n    println!(\"{x}\");\n    todo!();\n    matches!(x, None);\n    run(x);\n}\n";
    let sites = found(ASSERTS, &["callee"], text);
    let asserting: Vec<&str> =
        sites.iter().filter_map(|s| s.first()).map(String::as_str).filter(|c| callee.is_match(c)).collect();
    assert_eq!(
        asserting,
        [
            "assert",
            "assert_eq",
            "assert_ne",
            "debug_assert_eq",
            "assert",
            "pretty_assertions::assert_eq",
            "insta::assert_snapshot",
            "cmd.assert",
            "panic",
            "std::unreachable"
        ]
    );
}

#[test]
fn assert_true_is_trivial_and_a_real_condition_is_not() {
    let trivial = Regex::new(TRIVIAL).unwrap();
    for t in ["assert!(true)", "debug_assert!(true)", "assert!(true, \"always\")", "std::assert!( true )"] {
        assert!(trivial.is_match(t), "{t}");
    }
    for t in ["assert!(ok)", "assert!(true_ish())", "assert_eq!(true, ok)", "assert!(!true)"] {
        assert!(!trivial.is_match(t), "{t}");
    }
}

#[test]
fn an_equality_has_two_sides_when_each_is_one_node() {
    let text = "fn t() {\n    assert_eq!(x, x);\n    assert_eq!(MAX, 4, \"the cap\");\n    debug_assert_eq!(\"a\", NAME,);\n    assert!(a == b);\n    std::assert_eq!((1, 2), (1, 2));\n}\n";
    assert_eq!(
        found(EQUALITY, &["left", "right"], text),
        [["x", "x"], ["MAX", "4"], ["\"a\"", "NAME"], ["a", "b"], ["(1, 2)", "(1, 2)"]]
    );
}

#[test]
fn a_side_of_several_tokens_or_an_inequality_is_not_read() {
    // `f(x)` is two nodes in a token tree, `-x` an unnamed `-` and `x`:
    // reading one node of each side would call `assert_eq!(f(a), f(b))` and
    // `assert_eq!(x, -x)` tautologies.
    let text = "fn t() {\n    assert_eq!(f(a), f(b));\n    assert_eq!(a, b.c);\n    assert_eq!(-1, n);\n    assert_eq!(x, -x);\n    assert_eq!(&a, a);\n    assert_ne!(x, x);\n    assert!(a != a);\n    assert!(a == b && c);\n}\n";
    let f = found(EQUALITY, &["left", "right"], text);
    assert!(f.is_empty(), "{f:?}");
}

#[test]
fn a_write_under_a_missing_check_is_a_self_golden_and_one_after_it_is_not() {
    let text = "fn t() {\n    if !path.exists() {\n        fs::write(&path, render()).unwrap();\n    }\n    if !Path::new(GOLDEN).is_file() {\n        std::fs::File::create(GOLDEN).unwrap();\n    }\n    if !seen.exists() { log(); } else { fs::write(&seen, b).unwrap(); }\n    std::fs::write(&other, b).unwrap();\n    if path.exists() { fs::write(&path, b).unwrap(); }\n}\n";
    let t = tree(text);
    let writes: Vec<_> = captures(&RUST, "a.rs", &t, text, WRITE).iter().filter_map(|m| m.get("write")).collect();
    assert_eq!(writes.len(), 5);
    let guarded: Vec<&str> = captures(&RUST, "a.rs", &t, text, MISSING)
        .iter()
        .filter_map(|m| m.get("path"))
        .filter(|p| writes.iter().any(|w| guarded_write(p, w)))
        .map(|p| text_of(&p, text))
        .collect();
    assert_eq!(guarded, ["path", "Path::new(GOLDEN)"]);
}

#[test]
fn a_fixed_sleep_is_found_keyed_from_sleep_and_a_zero_one_is_not() {
    let text = "async fn t() {\n    std::thread::sleep(Duration::from_millis(50));\n    thread::sleep(WAIT);\n    tokio::time::sleep(Duration::from_secs(1)).await;\n    sleep(d);\n    thread::sleep(Duration::ZERO);\n    std::thread::sleep(std::time::Duration::from_millis(0));\n    tokio::time::sleep(Duration::from_secs( 0_u64 )).await;\n    thread::sleep(Duration::new(0, 0));\n    clock.sleep(d);\n    thread::yield_now();\n}\n";
    let t = tree(text);
    let keys: Vec<&str> = captures(&RUST, "a.rs", &t, text, SLEEPS)
        .iter()
        .filter_map(|m| {
            let sleep = m.get("sleep")?;
            let from = m.get("from").map_or(sleep.start_byte(), |n| n.start_byte());
            text.get(from..sleep.end_byte())
        })
        .collect();
    assert_eq!(keys, ["sleep(Duration::from_millis(50))", "sleep(WAIT)", "sleep(Duration::from_secs(1))", "sleep(d)"]);
}
