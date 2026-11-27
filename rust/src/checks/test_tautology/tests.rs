use serde_json::json;

use super::*;
use crate::checks::test_count::harness::{findings, keys};

fn found(files: &[(&str, &str)]) -> Vec<String> {
    keys(&findings(&TestTautology, json!({}), files))
}

#[test]
fn self_equal_constant_echo_and_self_golden_and_the_checks_they_resemble_are_not() {
    // The JavaScript's case (#41).
    let ts = [
        r#"import { MAX_COMPARE, slug } from "../src/a";"#,
        r#"test("t", () => {"#,
        "  assert.equal(slug, slug);",
        "  assert.equal(MAX_COMPARE, 4);",
        "  expect(cfg.TIMEOUT_MS).toBe(30_000);",
        "  assert.equal(slug(d), slug(e));",
        "  assert.equal(pick(MAX_COMPARE + 1).length, MAX_COMPARE);",
        r#"  assert.equal(row.totals.USD, "2");"#,
        "});",
        "if (process.env.WRITE_FIXTURES || !existsSync(FIXTURE)) writeFileSync(FIXTURE, render());",
        "if (!existsSync(OUT)) mkdirSync(OUT);",
    ]
    .join("\n");
    let py = [
        "def test_t():",
        "    assert reg.SIZE == 29",
        "    assert fingerprint.a == fingerprint.a",
        "    assert fingerprint(a) == fingerprint(b)",
        "    if not PIN.exists():",
        "        PIN.write_text(canonical())",
    ]
    .join("\n");
    let all = findings(
        &TestTautology,
        json!({}),
        &[
            ("test/a.test.ts", &ts),
            ("tests/test_a.py", &py),
            ("test/runtests.jl", "@test LIMIT == 10\n@test x == x\n@test f(x) == 3\n"),
        ],
    );
    assert_eq!(
        keys(&all),
        [
            "test/a.test.ts:constant-echo:MAX_COMPARE",
            "test/a.test.ts:constant-echo:cfg.TIMEOUT_MS",
            "test/a.test.ts:self-equal:slug",
            "test/a.test.ts:self-golden:FIXTURE",
            "test/runtests.jl:constant-echo:LIMIT",
            "test/runtests.jl:self-equal:x",
            "tests/test_a.py:constant-echo:reg.SIZE",
            "tests/test_a.py:self-equal:fingerprint.a",
            "tests/test_a.py:self-golden:PIN",
        ]
    );
    let of = |key: &str| all.iter().find(|f| f.key == key).map(|f| (f.severity, f.line));
    assert_eq!(of("slug"), Some((Severity::Low, 3)));
    assert_eq!(of("FIXTURE"), Some((Severity::Medium, 10)));
    assert_eq!(of("PIN"), Some((Severity::Medium, 5)));
}

#[test]
fn every_equality_form_is_read() {
    let js = "test('t', () => {\n  assert.deepStrictEqual(a.b , a.b, 'msg');\n  expect(x).toEqual(x);\n  expect(LIMIT).toStrictEqual(-1);\n});\n";
    let py = "class TestA(unittest.TestCase):\n    def test_a(self):\n        self.assertEqual(MAX_SIZE, 'big')\n        assert x.y == x . y, 'same'\n";
    assert_eq!(
        found(&[("a.test.js", js), ("test_a.py", py), ("test/runtests.jl", "@test(g == g)\n")]),
        [
            "a.test.js:constant-echo:LIMIT",
            "a.test.js:self-equal:a.b",
            "a.test.js:self-equal:x",
            "test/runtests.jl:self-equal:g",
            "test_a.py:constant-echo:MAX_SIZE",
            "test_a.py:self-equal:x.y",
        ]
    );
}

#[test]
fn the_nearest_false_positives_are_not_tautologies() {
    let js = [
        "test('t', () => {",
        "  assert.notEqual(f(a), f(a));",
        "  expect(f(a)).not.toBe(f(b));",
        "  assert.equal(maxSize, 4);",
        "  assert.equal(ID, 4);",
        "  assert.equal(LIMIT, OTHER_LIMIT);",
        "  // assert.equal(x, x);",
        "  const s = 'assert.equal(x, x)';",
        "});",
        "if (!existsSync(OUT)) { mkdirSync(OUT); } else { writeFileSync(OUT, x); }",
        "if (!existsSync(DIR)) mkdirSync(DIR);",
        "writeFileSync(join(DIR, 'a'), x);",
        "if (existsSync(P)) writeFileSync(P, x);",
    ]
    .join("\n");
    let py = "def test_a():\n    assert a == b == a\n    assert f(a) != f(a)\n    if not P.exists():\n        pytest.skip('no fixture')\n    P.write_text(x)\n";
    let jl = "@test f(x) ≈ f(x)\nif !isfile(P)\n    @warn \"missing\"\nelse\n    write(P, x)\nend\n";
    let none: [&str; 0] = [];
    assert_eq!(found(&[("a.test.js", &js), ("test_a.py", py), ("test/runtests.jl", jl)]), none);
}

#[test]
fn a_golden_written_when_missing_in_every_language() {
    let js = "const FIX = 'f.json';\nif (!fs.existsSync(FIX)) {\n  fs.writeFileSync(FIX, render());\n}\n";
    let py = "if not os.path.exists(GOLDEN):\n    with open(GOLDEN, 'w') as f:\n        json.dump(out, f)\n";
    let jl = "if !isfile(REF)\n    write(REF, render())\nend\n";
    assert_eq!(
        found(&[("a.test.js", js), ("test_a.py", py), ("test/runtests.jl", jl)]),
        ["a.test.js:self-golden:FIX", "test/runtests.jl:self-golden:REF", "test_a.py:self-golden:GOLDEN"]
    );
}

#[test]
fn runtime_code_is_not_judged() {
    assert!(found(&[("src/a.js", "assert.equal(x, x);\nif (!existsSync(P)) writeFileSync(P, d);\n")]).is_empty());
}

#[test]
fn settings_are_refused_by_name() {
    let mut s = serde_json::Map::new();
    s.insert("constants".into(), json!([]));
    assert_eq!(TestTautology.validate(&s), Err("constants: unknown setting".to_owned()));
}

#[test]
fn a_determinism_test_and_a_function_output_checked_against_its_input_are_not_tautologies() {
    // the first pilot's and the second pilot's cases (#115).
    let js = [
        r#"import { judgeEnv } from "../env.mjs";"#,
        r#"import * as cfg from "../cfg.mjs";"#,
        r#"test("maps its argument", () => {"#,
        r#"  const out = judgeEnv({}, "/tmp/x");"#,
        r#"  assert.equal(out.TMPDIR, "/tmp/x");"#,
        "  assert.equal(slug(d), slug(d));",
        "  assert.deepEqual(new Map(a), new Map(a));",
        "  assert.equal(await read(p), await read(p));",
        "  assert.equal(cfg.TIMEOUT_MS, 30);",
        "});",
    ]
    .join("\n");
    let py = "def test_same_trace_same_bytes():\n    assert build(\"x\") == build(\"x\")\n    assert fingerprint(a) == fingerprint(a)\n";
    let jl = "@test f(x) == f(x)\n@test(g(1) == g(1))\n@test @m(x) == @m(x)\n";
    let rs = "#[test]\nfn same() {\n    assert_eq!(build(\"x\"), build(\"x\"));\n    assert_eq!(v!(1), v!(1));\n}\n";
    // The module's constant is still a constant, beside them.
    assert_eq!(
        found(&[("test/a.test.mjs", &js), ("tests/test_c.py", py), ("test/runtests.jl", jl), ("tests/same.rs", rs)]),
        ["test/a.test.mjs:constant-echo:cfg.TIMEOUT_MS"]
    );
}
