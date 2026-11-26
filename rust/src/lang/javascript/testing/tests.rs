use std::time::Duration;

use crate::lang::testing::tests_of;
use crate::lang::{JAVASCRIPT, parse, text_of};

/// (name, has a body) for each test in `text`.
fn tests(path: &str, text: &str) -> Vec<(String, bool)> {
    let parsed = parse(&JAVASCRIPT, path, text, Duration::from_secs(5));
    assert!(parsed.issues.is_empty(), "{path}: {:?}", parsed.issues);
    let tree = parsed.tree.unwrap();
    tests_of(&JAVASCRIPT, &tree, text)
        .into_iter()
        .map(|t| (t.name.unwrap_or_else(|| "?".into()), t.body.is_some()))
        .collect()
}

fn names(path: &str, text: &str) -> Vec<String> {
    tests(path, text).into_iter().map(|(n, _)| n).collect()
}

#[test]
fn it_test_and_their_chains_are_tests_and_a_describe_is_not() {
    // The JavaScript's case (#18): `it.skip` counts, a string holding `it(` does not.
    let text = "describe(\"g\", () => {\n  it(\"a\", () => {});\n  test.each([1, 2])(\"b %i\", () => {});\n  it.skip(\"c\", () => {});\n  const s = \"it(\";\n});\n";
    for path in ["a.js", "a.ts", "a.tsx"] {
        assert_eq!(names(path, text), ["a", "b %i", "c"], "{path}");
    }
}

#[test]
fn every_modifier_chain_is_one_test() {
    let text = "test.concurrent.each([[1]])('a', async () => {});\nit.only('b', function () {});\ntest.each`\n  x\n  ${1}\n`('c', () => {});\ntest.failing('d', () => {});\nit.todo('e');\n";
    assert_eq!(
        tests("a.ts", text),
        [("a".into(), true), ("b".into(), true), ("c".into(), true), ("d".into(), true), ("e".into(), false)]
    );
}

#[test]
fn a_test_in_a_comment_or_string_is_not_a_test() {
    let text = "// it(\"x\", () => {})\n/* test(\"y\", () => {}) */\nconst s = 'test(\"z\", () => {})';\nconst t = `it(\"w\", () => {})`;\n";
    assert!(names("a.js", text).is_empty());
}

#[test]
fn near_names_are_not_tests() {
    let text =
        "suite('a', () => {});\nmy.it('b', () => {});\ntest.each([1]);\nxit('c', () => {});\ntesting('d', () => {});\n";
    assert!(names("a.js", text).is_empty());
}

#[test]
fn a_skipped_test_has_no_body_to_judge() {
    assert_eq!(tests("a.js", "it.skip('a', () => { run(); });\n"), [("a".into(), false)]);
}

#[test]
fn the_body_is_the_callback_wherever_it_sits() {
    let text = "test('a', { timeout: 5 }, async (t) => { t.ok(1); });\n";
    let parsed = parse(&JAVASCRIPT, "a.js", text, Duration::from_secs(5));
    let tree = parsed.tree.unwrap();
    let found = tests_of(&JAVASCRIPT, &tree, text);
    assert_eq!(found.len(), 1);
    assert_eq!(text_of(&found[0].body.unwrap(), text), "{ t.ok(1); }");
}
