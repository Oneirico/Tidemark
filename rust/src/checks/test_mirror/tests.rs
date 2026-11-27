use serde_json::json;

use super::*;
use crate::checks::test_count::harness::{findings, keys};

fn found(settings: Value, files: &[(&str, &str)]) -> Vec<String> {
    keys(&findings(&TestMirror, settings, files))
}

const CART: &str = r#"export function total(items) {
  // Prices are in cents.
  return items.reduce((s, i) => s + i.price, 0);
}
export const add = (a, b) => a + b;
export const name = (u) => u;
export function encode(s) { return btoa(s); }
export function decode(s) { return atob(s); }
export function fastSum(xs) { let n = 0; for (const x of xs) n += x; return n; }
export const domain = (run) => `reg-${run}.example`;
"#;

#[test]
fn an_expected_value_computed_by_the_functions_own_body_is_a_mirror_and_an_oracle_is_not() {
    let ts = [
        r#"import { add, decode, domain, encode, fastSum, name, total } from "../src/cart";"#,
        r#"test("total", () => {"#,
        "  expect(total(cart)).toBe(cart.reduce((s, i) => s + i.price, 0));",
        "  assert.equal(add(2, 3), 2 + 3);",
        "  expect(add(x, x)).toBe(x + x);",
        "  expect(add(2, 3)).toBe(5);",
        "  expect(add(2, 3)).toBe(3 + 2);",
        "  expect(total(cart)).toBe(cart.reduce((s, i) => s + i.cost, 0));",
        "  expect(total([a])).toBe(a.price);",
        "  expect(name(u)).toBe(u);",
        "  expect(fastSum(xs)).toBe(xs.reduce((s, x) => s + x, 0));",
        "  expect(helper(1)).toBe(1 * 2);",
        // A formatter's expected value is written as the literal it formats.
        "  expect(domain(run)).toBe(`reg-${run}.example`);",
        "});",
        "function helper(n) { return n * 2; }",
        // A property: what holds for every input, not the code restated.
        r#"test("round trip", () => {"#,
        "  fc.assert(fc.property(fc.string(), (s) => { expect(decode(encode(s))).toEqual(s); }));",
        "});",
    ]
    .join("\n");
    let all = findings(&TestMirror, json!({}), &[("src/cart.ts", CART), ("test/cart.test.ts", &ts)]);
    assert_eq!(
        keys(&all),
        ["test/cart.test.ts:mirror:add", "test/cart.test.ts:mirror:add", "test/cart.test.ts:mirror:total"]
    );
    let total = all.iter().find(|f| f.key == "total").unwrap();
    assert_eq!((total.severity, total.line), (Severity::Medium, 3));
    assert!(total.message.contains("items.reduce((s, i) => s + i.price, 0)"), "{}", total.message);
}

#[test]
fn mirrors_are_read_in_python_and_julia_through_docstrings_methods_and_short_forms() {
    let py = "def net(gross, rate):\n    \"\"\"Net of tax.\"\"\"\n    return gross * (1 - rate)\n\nclass Till:\n    def due(self, n):\n        return n * self.k\n";
    let test_py = [
        "def test_net():",
        "    assert net(g, r) == g * (1 - r)",
        "    assert net(100, 0.2) == 80",
        "    assert till.due(n) == n * till.k",
        "    assert till.due(n) == n * self.k",
    ]
    .join("\n");
    assert_eq!(
        found(
            json!({}),
            &[
                ("src/price.py", py),
                ("tests/test_price.py", &test_py),
                ("src/x.jl", "dbl(x) = x * 2\nfunction inc(x)\n  return x + 1\nend\n"),
                ("test/runtests.jl", "@test dbl(3) == 3 * 2\n@test dbl(3) == 6\n@test inc(y) == y + 1\n"),
            ]
        ),
        [
            "test/runtests.jl:mirror:dbl",
            "test/runtests.jl:mirror:inc",
            "tests/test_price.py:mirror:due",
            "tests/test_price.py:mirror:net",
        ]
    );
}

/// Setup and assertions copied word for word, one literal apart: what one
/// table-driven test says once.
const COPIED_TS: &str = r#"test("periods", () => {
  const race = start(db, "periods", "customers");
  settle(db, race);
  expect(race.moved).toEqual({ retried: 1, reverted: 1 });
});
test("same table", () => {
  const race = start(db, "periods", "periods");
  settle(db, race);
  expect(race.moved).toEqual({ retried: 1, reverted: 1 });
});"#;

#[test]
fn tests_that_copy_their_body_but_a_literal_are_duplicates_and_one_table_driven_test_is_not() {
    let py = [
        "def test_one():\n    race = start(db, 'periods', 'customers')\n    settle(db, race)\n    assert race.moved == 1\n",
        "def test_two():\n    # the same, with a comment\n    race = start(db, 'periods', 'periods')\n    settle(db, race)\n    assert race.moved == 1\n",
    ]
    .join("\n");
    let rs = [
        "#[test]\nfn one() {\n    let race = start(&db, \"a\");\n    settle(&db, &race);\n    assert_eq!(race.moved, 1);\n}",
        "#[test]\nfn two() {\n    let race = start(&db, \"b\");\n    settle(&db, &race);\n    assert_eq!(race.moved, 1);\n}",
    ]
    .join("\n");
    // The same body, its literals from a table, run from one loop or one `each`.
    let table = [
        r#"for (const t of ["customers", "periods"]) {"#,
        r#"  test(`race ${t}`, () => { const race = start(db, "periods", t); settle(db, race); expect(race.moved).toEqual(1); });"#,
        "}",
    ]
    .join("\n");
    let files =
        [("test/a.test.ts", COPIED_TS), ("test/b.test.ts", &table), ("tests/test_a.py", &py), ("tests/a_test.rs", &rs)];
    let all = findings(&TestMirror, json!({}), &files);
    assert_eq!(
        keys(&all),
        ["test/a.test.ts:duplicate:same table", "tests/a_test.rs:duplicate:two", "tests/test_a.py:duplicate:test_two"]
    );
    let same = all.iter().find(|f| f.key == "same table");
    assert_eq!(same.map(|f| (f.severity, f.line)), Some((Severity::Low, 6)));
    assert!(same.is_some_and(|f| f.message.contains("\"periods\"") && f.message.contains("2 of its 3 statements")));
    // A larger floor leaves the short bodies alone.
    assert!(found(json!({"minDuplicateTokens": 40}), &[("test/a.test.ts", COPIED_TS)]).is_empty());
}

#[test]
fn tests_whose_differing_literals_are_their_point_are_cases_not_duplicates() {
    // One line each into a shared helper: the literals are the case, and the
    // name says which requirement it is.
    let one_line = [
        r#"test("upper", () => { expect(slug("A b")).toBe("a-b"); });"#,
        r#"test("space", () => { expect(slug(" c ")).toBe("c"); });"#,
        r#"test("unknown", async () => assert.ok((await ask("drop", admin)).reasons.includes("unknown")));"#,
        r#"test("inherited", async () => assert.ok((await ask("constructor", admin)).reasons.includes("unknown")));"#,
    ]
    .join("\n");
    // Two statements, both carrying what differs: the input and what it gives.
    let cases = [
        r#"test("a changed step", () => { const c = BOT.replace("Click a", "Click b"); assert.match(classify(BOT, c).reasons[0], /outside/); });"#,
        r#"test("a changed import", () => { const c = BOT.replace("Library A", "Library B"); assert.match(classify(BOT, c).reasons[0], /outside/); });"#,
        r#"test("wide", () => { const m = margins(2000); assert.equal(m.left, mono("North  67") + 10); assert.equal(m.right, mono("Berlin  67") + 10); });"#,
        r#"test("narrow", () => { const m = margins(560); assert.equal(m.left, mono("North") + 10); assert.equal(m.right, mono("Berlin") + 10); });"#,
    ]
    .join("\n");
    // Already tables: two parametrised tests with one body are two requirements.
    let each = [
        r#"test.each([["A b"], ["B c"]])("refused %s", (s) => { const r = lint(bot(s)); expect(r.rules).toContain("argument"); });"#,
        r#"test.each([["C d"], ["D e"]])("locator %s", (s) => { const r = lint(bot(s)); expect(r.rules).toContain("argument"); });"#,
    ]
    .join("\n");
    let py = [
        "@pytest.mark.parametrize('step', ['a', 'b'])\ndef test_refused(step):\n    assert rules(bot(step)) & {'argument'}, step\n",
        "@pytest.mark.parametrize('step', ['c', 'd'])\ndef test_locator(step):\n    assert rules(bot(step)) & {'argument'}, step\n",
        // Strings with escapes in them differ in their words, not their escapes.
        "def test_shadow():\n    tail = \"\\nFill Secret\\n    [Arguments]    ${a}\\n\"\n    check(tail)\n    assert 'shadow' in rules(bot('Log') + tail)\n",
        "def test_embedded():\n    tail = \"\\nFill ${what}\\n    [Arguments]    ${a}\\n\"\n    check(tail)\n    assert 'shadow' in rules(bot('Log') + tail)\n",
    ]
    .join("\n");
    let rs = [
        "#[test_case(1)]\n#[test_case(2)]\nfn one(n: u8) {\n    let race = start(&db, n);\n    assert_eq!(race.moved, 1);\n}",
        "#[test_case(3)]\nfn two(n: u8) {\n    let race = start(&db, n);\n    assert_eq!(race.moved, 1);\n}",
    ]
    .join("\n");
    let files = [
        ("test/a.test.ts", one_line.as_str()),
        ("test/b.test.ts", &cases),
        ("test/c.test.ts", &each),
        ("tests/test_a.py", &py),
        ("tests/a_test.rs", &rs),
    ];
    assert_eq!(found(json!({}), &files), Vec::<String>::new());
}

#[test]
fn tests_that_differ_in_a_fixture_are_two_cases() {
    // Each literal is a source text the test is about, named for what it shows.
    let rs = [
        "#[test]\nfn a_docstring_is_prose() {\n    let src = \"def f():\\n    \\\"\\\"\\\"Calls it.\\\"\\\"\\\"\\n\";\n    assert!(found(&[(\"a.py\", src)]).is_empty());\n}",
        "#[test]\nfn a_comparison_is_not_a_branch() {\n    let src = \"if (mode === 'production') a();\\n\";\n    assert!(found(&[(\"a.ts\", src)]).is_empty());\n}",
        "#[test]\nfn a_long_one_line_input() {\n    let src = \"const veryLongName = anotherVeryLongName + 1;\";\n    assert!(found(&[(\"a.ts\", src)]).is_empty());\n}",
    ]
    .join("\n");
    assert_eq!(found(json!({}), &[("tests/a_test.rs", &rs)]), Vec::<String>::new());
}

#[test]
fn snapshots_over_the_count_or_the_size_are_measured_per_file() {
    let ts = [
        r#"test("render", () => {"#,
        "  expect(render(a)).toMatchSnapshot();",
        "  expect(render(b)).toMatchSnapshot();",
        "  expect(() => boom()).toThrowErrorMatchingSnapshot();",
        "  expect(render(c)).toMatchInlineSnapshot(`",
        "    <div>",
        "      c",
        "    </div>",
        "  `);",
        "  expect(render(c)).toMatch(/div/);",
        "});",
    ]
    .join("\n");
    let py = "def test_r(snapshot):\n    assert render(a) == snapshot\n    assert render(b) == snapshot(\"\"\"\n    b\n    \"\"\")\n    snapshot.assert_match(render(c), 'c.txt')\n    assert render(d) == expected\n";
    let rs = "#[test]\nfn r() {\n    insta::assert_snapshot!(render(a));\n    assert_debug_snapshot!(b);\n    assert_eq!(c, d);\n}\n";
    let jl = "@test_reference \"a.txt\" render(a)\n@test_reference \"b.txt\" render(b)\n@test render(c) == d\n";
    let settings = json!({"maxSnapshots": 1, "maxSnapshotLines": 3});
    let all = findings(
        &TestMirror,
        settings.clone(),
        &[("test/a.test.ts", &ts), ("tests/test_a.py", py), ("tests/a_test.rs", rs), ("test/runtests.jl", jl)],
    );
    let measured: Vec<(String, Option<u64>)> =
        all.iter().map(|f| (format!("{}:{}", f.file, f.rule), f.measure)).collect();
    assert_eq!(
        measured,
        [
            ("test/a.test.ts:snapshot-count".to_owned(), Some(4)),
            ("test/a.test.ts:snapshot-size".to_owned(), Some(5)),
            ("tests/test_a.py:snapshot-count".to_owned(), Some(3)),
            ("tests/a_test.rs:snapshot-count".to_owned(), Some(2)),
            ("test/runtests.jl:snapshot-count".to_owned(), Some(2)),
        ]
    );
    assert!(all.iter().all(|f| f.key == "file" && f.severity == Severity::Low));
    // Under the defaults, none of these is spam.
    assert_eq!(found(json!({}), &[("test/a.test.ts", &ts), ("tests/test_a.py", py)]), Vec::<String>::new());
}

#[test]
fn settings_are_validated() {
    let check = TestMirror;
    let object = |v: Value| v.as_object().cloned().unwrap_or_default();
    assert!(
        check.validate(&object(json!({"maxSnapshots": 5, "maxSnapshotLines": 9, "minDuplicateTokens": 30}))).is_ok()
    );
    assert_eq!(check.validate(&object(json!({"maxSnapshot": 5}))), Err("maxSnapshot: unknown setting".to_owned()));
    assert!(check.validate(&object(json!({"maxSnapshots": 0}))).is_err());
}
