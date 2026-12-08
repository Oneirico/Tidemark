use serde_json::json;

use super::*;
use crate::checks::test_count::harness::{findings, keys};

fn found(settings: serde_json::Value, files: &[(&str, &str)]) -> Vec<String> {
    keys(&findings(&TestAssertions, settings, files))
}

#[test]
fn none_is_medium_trivial_is_low_and_a_configured_helper_counts() {
    // The JavaScript's case (#22).
    let ts = [
        r#"it("calls only", () => { run(); });"#,
        r#"it("trivially", () => { const x = make(); expect(x).toBeDefined(); });"#,
        r#"it("really", () => { expect(add(1, 2)).toBe(3); });"#,
        r#"test("through a helper", () => { expectSnapshot(render()); });"#,
        r#"it.todo("later");"#,
    ]
    .join("\n");
    let py = "def test_nothing():\n    run()\n\ndef test_true():\n    assert True\n\ndef test_real():\n    assert add(1, 2) == 3\n";
    let all = findings(
        &TestAssertions,
        json!({ "assertions": ["expectSnapshot"] }),
        &[("a.test.ts", &ts), ("test_a.py", py)],
    );
    assert_eq!(
        keys(&all),
        [
            "a.test.ts:none:calls only",
            "a.test.ts:trivial:trivially",
            "test_a.py:none:test_nothing",
            "test_a.py:trivial:test_true"
        ]
    );
    let severity = |key: &str| all.iter().find(|f| f.key == key).map(|f| (f.severity, f.line));
    assert_eq!(severity("calls only"), Some((Severity::Medium, 1)));
    assert_eq!(severity("trivially"), Some((Severity::Low, 2)));
    assert_eq!(severity("test_nothing"), Some((Severity::Medium, 1)));
    // Without the setting, the helper is not known to assert.
    let bare = found(json!({}), &[("a.test.ts", &ts)]);
    assert!(bare.contains(&"a.test.ts:none:through a helper".to_owned()), "{bare:?}");
}

#[test]
fn a_local_helper_that_asserts_or_calls_one_that_does_counts() {
    // The JavaScript's case (#22).
    let js = [
        "const refused = async (input, re) => {",
        "  await assert.rejects(run(input), re);",
        "};",
        "function refusedTwice(a) { refused(a, /x/); refused(a, /y/); }",
        "function setup() { return make(); }",
        r#"test("via helper", async () => { await refused({}, /no/); });"#,
        r#"test("via helper of helper", () => { refusedTwice({}); });"#,
        r#"test("via a helper that asserts nothing", () => { setup(); });"#,
    ]
    .join("\n");
    assert_eq!(found(json!({}), &[("a.test.mjs", &js)]), ["a.test.mjs:none:via a helper that asserts nothing"]);
}

#[test]
fn an_expression_bodied_helper_and_a_python_method_helper_count() {
    let js = "const named = (x) => assert.ok(x);\ntest('a', () => { named(1); });\n";
    let py = "class TestA:\n    def check(self, x):\n        assert x > 1\n\n    def test_a(self):\n        self.check(2)\n\n    def test_b(self):\n        self.make()\n";
    assert_eq!(found(json!({}), &[("a.test.js", js), ("tests/test_a.py", py)]), ["tests/test_a.py:none:test_b"]);
}

#[test]
fn every_way_of_asserting_is_an_assertion() {
    let js = [
        "test('a', (t) => { t.is(f(), 1); });",
        "test('b', () => { f().should.equal(1); });",
        "test('c', () => { sinon.assert.calledOnce(spy); });",
        "test('d', () => { expect(x).not.toBeDefined(); });",
        "test('e', async () => { await expect(p).rejects.toThrow(); });",
        "test('f', () => { assert(f()); });",
    ]
    .join("\n");
    let py = [
        "def test_a():\n    with pytest.raises(ValueError):\n        f()\n",
        "def test_b(self):\n    self.assertEqual(f(), 1)\n",
        "def test_c():\n    m.assert_called_once()\n",
        "def test_d():\n    assert_frame_equal(a, b)\n",
    ]
    .join("\n");
    assert!(found(json!({}), &[("a.test.js", &js), ("test_a.py", &py)]).is_empty());
}

#[test]
fn a_fast_check_property_asserts_through_what_its_predicate_returns() {
    // The property is the assertion: fast-check fails the run on `false`.
    let ts = [
        "import fc from 'fast-check';",
        "test('round trip', () => { fc.assert(fc.property(fc.string(), (d) => decode(encode(d)) === d), { numRuns: 500 }); });",
        "test('async', async () => { await fc.assert(fc.asyncProperty(fc.string(), async (d) => (await load(d)) === d)); });",
        "test('returns', () => { fc.assert(fc.property(fc.nat(), function (n) { if (n < 0) return false; return f(n) >= 0; })); });",
        "test('only in an if', () => { fc.assert(fc.property(fc.nat(), (n) => { if (n > 3) { return g(n); } })); });",
        "test('named import', () => { assert(property(nat(), (n) => n + 0 === n)); });",
        "test('expect inside', () => { fc.assert(fc.property(fc.nat(), (n) => { expect(sort([n])).toEqual([n]); })); });",
    ]
    .join("\n");
    assert!(found(json!({}), &[("a.property.test.ts", &ts)]).is_empty());
}

#[test]
fn the_nearest_misses_a_property_that_cannot_fail_or_is_never_asserted() {
    let ts = [
        // A predicate that returns nothing, with no assertion in it.
        "test('block, no return', () => { fc.assert(fc.property(fc.nat(), (n) => { f(n); })); });",
        // `fc.check` reports and never fails.
        "test('check only', () => { fc.check(fc.property(fc.nat(), (n) => f(n) === n)); });",
        // A property built and never run.
        "test('built only', () => { const p = fc.property(fc.nat(), (n) => f(n) === n); });",
        // A predicate that is always true.
        "test('always true', () => { fc.assert(fc.property(fc.nat(), () => true)); });",
        // Hollow inside: only a trivial expect.
        "test('trivial inside', () => { fc.assert(fc.property(fc.nat(), (n) => { expect(f(n)).toBeDefined(); })); });",
    ]
    .join("\n");
    assert_eq!(
        found(json!({}), &[("a.property.test.ts", &ts)]),
        [
            "a.property.test.ts:none:block, no return",
            "a.property.test.ts:none:built only",
            "a.property.test.ts:none:check only",
            "a.property.test.ts:trivial:always true",
            "a.property.test.ts:trivial:trivial inside"
        ]
    );
}

#[test]
fn one_real_assertion_among_trivial_ones_is_enough() {
    let js = "test('a', () => { expect(x).toBeDefined(); expect(x.n).toBe(2); });\ntest('b', () => { assert.ok(true); expect(true).toBe(true); });\n";
    assert_eq!(found(json!({}), &[("a.test.js", js)]), ["a.test.js:trivial:b"]);
}

#[test]
fn an_assertion_in_a_comment_or_string_is_none() {
    // The line scanner read the structure view, so a quoted `expect(` was
    // already not one; the tree agrees, and a comment is not one either.
    let js = "test('a', () => {\n  // expect(x).toBe(1)\n  const s = 'assert.equal(a, b)';\n  run(s);\n});\n";
    let py = "def test_a():\n    # assert x\n    s = 'assert x'\n";
    assert_eq!(
        found(json!({}), &[("a.test.js", js), ("test_a.py", py)]),
        ["a.test.js:none:a", "test_a.py:none:test_a"]
    );
}

#[test]
fn runtime_code_julia_and_tests_without_bodies_are_not_judged() {
    let files = [
        ("src/a.js", "it('a', () => { run(); });\n"),
        ("test/runtests.jl", "@test f()\n"),
        ("a.test.js", "it.skip('a', () => { run(); });\nit.todo('b');\n"),
    ];
    assert!(found(json!({}), &files).is_empty());
}

#[test]
fn settings_are_checked_by_name_type_and_pattern() {
    let check = |v: serde_json::Value| TestAssertions.validate(v.as_object().unwrap());
    assert_eq!(check(json!({ "assertions": ["expectSnapshot", "assertValid\\w*"] })), Ok(()));
    assert_eq!(check(json!({ "assertion": [] })), Err("assertion: unknown setting".to_owned()));
    assert!(check(json!({ "assertions": "expectSnapshot" })).is_err());
    assert!(check(json!({ "assertions": [1] })).is_err());
    assert!(check(json!({ "assertions": ["(unclosed"] })).is_err());
}

#[test]
fn a_rust_helper_is_followed_whether_free_or_a_method() {
    // A Rust function is named `Type::name` and called `Self::name(…)`,
    // `self.name()` or `name(…)`: the last segment is what is followed.
    let rs = [
        "struct Kit;",
        "impl Kit {",
        "    fn same(a: u8, b: u8) { assert_eq!(a, b); }",
        "    fn make() -> u8 { 1 }",
        "}",
        "fn plain(x: u8) { assert!(x > 0); }",
        "#[test]",
        "fn via_method() { Kit::same(1, 1); }",
        "#[test]",
        "fn via_free() { plain(1); }",
        "#[test]",
        "fn via_a_helper_that_asserts_nothing() { Kit::make(); }",
    ]
    .join("\n");
    assert_eq!(found(json!({}), &[("a/tests.rs", &rs)]), ["a/tests.rs:none:via_a_helper_that_asserts_nothing"]);
}

#[test]
fn a_helper_an_imported_module_defines_counts_one_of_the_same_name_elsewhere_does_not() {
    // A pilot's case (#114): the helper asserts in a module the test imports.
    let helpers = "def holds(x, want):\n    assert x == want\n\ndef make():\n    return 1\n";
    let test =
        "from helpers import holds, make\n\ndef test_double():\n    holds(2 * 2, 4)\n\ndef test_made():\n    make()\n";
    assert_eq!(
        found(json!({}), &[("tests/helpers.py", helpers), ("tests/test_a.py", test)]),
        ["tests/test_a.py:none:test_made"]
    );
    // A `holds` the test file never imports proves nothing about this one.
    let unimported = "def test_double():\n    holds(2 * 2, 4)\n";
    assert_eq!(
        found(json!({}), &[("tests/helpers.py", helpers), ("tests/test_b.py", unimported)]),
        ["tests/test_b.py:none:test_double"]
    );
    // As a module's member, and through a helper that calls another's.
    let world = "from helpers import holds\n\ndef walks(x):\n    holds(x, 1)\n";
    let test = "import world\n\ndef test_walks():\n    world.walks(1)\n";
    let all = [("lib/helpers.py", helpers), ("lib/world.py", world), ("lib/test_w.py", test)];
    assert!(found(json!({}), &all).is_empty());
}

#[test]
fn a_javascript_helper_exported_by_a_relative_module_counts() {
    // The same in JavaScript (#114).
    let helpers = "import assert from 'node:assert';\nexport const holds = (x, w) => assert.equal(x, w);\nexport const make = () => 1;\n";
    let test = [
        "import { holds, make } from './world.js';",
        r#"test("doubles", () => { holds(2 * 2, 4); });"#,
        r#"test("makes", () => { make(); });"#,
    ]
    .join("\n");
    assert_eq!(
        found(json!({}), &[("test/world.js", helpers), ("test/a.test.mjs", &test)]),
        ["test/a.test.mjs:none:makes"]
    );
}
