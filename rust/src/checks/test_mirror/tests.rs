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
"#;

#[test]
fn an_expected_value_computed_by_the_functions_own_body_is_a_mirror_and_an_oracle_is_not() {
    let ts = [
        r#"import { add, decode, encode, fastSum, name, total } from "../src/cart";"#,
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

#[test]
fn tests_that_differ_only_in_literals_are_duplicates_and_one_table_driven_test_is_not() {
    let ts = [
        r#"test("upper", () => { expect(slug("A b")).toBe("a-b"); });"#,
        r#"test("space", () => { expect(slug(" c ")).toBe("c"); });"#,
        r#"test("other", () => { expect(kebab(" c ")).toBe("c"); });"#,
        r#"test("short", () => { run("a"); });"#,
        r#"test("short too", () => { run("b"); });"#,
    ]
    .join("\n");
    // The same body, its literals from a table, run from one loop or one `each`.
    let table = [
        r#"for (const [a, b] of [["A b", "a-b"], [" c ", "c"]]) {"#,
        "  test(`slug ${a}`, () => { expect(slug(a)).toBe(b); });",
        "}",
    ]
    .join("\n");
    let each = r#"test.each([["A b", "a-b"], [" c ", "c"]])("slug %s", (a, b) => { expect(slug(a)).toBe(b); });"#;
    let py = [
        "def test_one():\n    assert parse('1') == 1\n",
        "def test_two():\n    # the same, with a comment\n    assert parse('2') == 2\n",
        "@pytest.mark.parametrize('s, n', [('1', 1), ('2', 2)])\ndef test_table(s, n):\n    assert parse(s) == n\n",
    ]
    .join("\n");
    let rs = [
        "#[test]\nfn one() {\n    assert_eq!(parse(\"1\"), Some(1));\n}",
        "#[test]\nfn two() {\n    assert_eq!(parse(\"22\"), Some(22));\n}",
        "#[test]\nfn none() {\n    assert_eq!(parse(\"x\"), None);\n}",
    ]
    .join("\n");
    let all = findings(
        &TestMirror,
        json!({}),
        &[
            ("test/a.test.ts", &ts),
            ("test/b.test.ts", &table),
            ("test/c.test.ts", each),
            ("tests/test_a.py", &py),
            ("tests/a_test.rs", &rs),
        ],
    );
    assert_eq!(
        keys(&all),
        ["test/a.test.ts:duplicate:space", "tests/a_test.rs:duplicate:two", "tests/test_a.py:duplicate:test_two"]
    );
    let space = all.iter().find(|f| f.key == "space");
    assert_eq!(space.map(|f| (f.severity, f.line)), Some((Severity::Low, 2)));
    assert!(space.is_some_and(|f| f.message.contains("\"upper\"")));
    // A smaller floor reaches the one-line bodies.
    assert!(
        found(json!({"minDuplicateTokens": 2}), &[("test/a.test.ts", &ts)])
            .contains(&"test/a.test.ts:duplicate:short too".to_owned())
    );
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
