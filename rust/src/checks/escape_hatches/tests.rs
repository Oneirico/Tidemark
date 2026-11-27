use serde_json::json;

use super::testkit::{run, summary};
use super::*;

fn found(files: &[(&str, &str)]) -> Vec<String> {
    summary(&run(&EscapeHatches, files, json!({})))
}

#[test]
fn comment_hatches_count_in_comments_only_and_only_is_high() {
    let got = found(&[
        ("a.py", "x = 1  # noqa\ny = 2  # noqa: E501\nmsg = 'add # noqa to silence'\nz = f()  # type: ignore\n"),
        ("a.ts", "const m = \"use @ts-ignore\";\n// @ts-ignore\nconst v = x as any;\n"),
        ("a.test.ts", "it.only('x', () => {});\n"),
    ]);
    assert_eq!(
        got,
        [
            "a.py:noqa-bare@1:medium",
            "a.py:noqa@2:low",
            "a.py:type-ignore-bare@4:medium",
            "a.test.ts:test-only@1:high",
            "a.ts:any@3:low",
            "a.ts:ts-ignore@2:medium",
        ]
    );
}

#[test]
fn a_hatch_inside_a_string_is_text_not_code() {
    let got = found(&[(
        "a.test.ts",
        "const fixture = { \"x.test.ts\": \"it.only(1); const v = y as any; // @ts-ignore\" };\nit.only(\"real\", () => {});\n",
    )]);
    assert_eq!(got, ["a.test.ts:test-only@2:high"]);
}

#[test]
fn javascript_suppressions_skips_and_any() {
    let src = "/* eslint-disable */\n// eslint-disable-next-line no-x\n/* eslint-disable-line */\n// @ts-nocheck\n\
               // @ts-expect-error\n/* istanbul ignore next */\nit.skip('a', f);\nxit('b', f);\n\
               test('c', { skip: true }, f);\nlet r: Record<string, any> = {};\n";
    assert_eq!(
        found(&[("a.test.ts", src)]),
        [
            "a.test.ts:any@10:low",
            "a.test.ts:eslint-disable-file@1:medium",
            "a.test.ts:eslint-disable@2:low",
            "a.test.ts:eslint-disable@3:low",
            "a.test.ts:no-cover@6:low",
            "a.test.ts:test-skip@7:low",
            "a.test.ts:test-skip@8:low",
            "a.test.ts:test-skip@9:low",
            "a.test.ts:ts-expect-error@5:low",
            "a.test.ts:ts-nocheck@4:high",
        ]
    );
}

#[test]
fn javascript_near_misses_are_not_hatches() {
    // `any` as a name, `skip` as a value, an `only` that is not a test's.
    let src = "const any = 1;\nPromise.any([p]);\nconst o = { skip: false };\nlist.only(1);\nconst s = 'it.skip(';\n";
    assert!(found(&[("a.test.js", src), ("b.ts", "type Any = unknown;\nlet company: string;\n")]).is_empty());
}

#[test]
fn a_directive_in_a_multiline_comment_is_reported_on_its_own_line() {
    let got = found(&[("a.ts", "/**\n * docs\n * @ts-ignore\n */\nconst a = 1;\n")]);
    assert_eq!(got, ["a.ts:ts-ignore@3:medium"]);
}

// The JavaScript scanner looked for these in comments only, so a skip written
// as code never counted; the tree finds the decorator and the call.
#[test]
fn python_skips_are_counted_as_code() {
    let src = "@pytest.mark.skip(reason='x')\ndef test_a(): pass\n@unittest.skip\ndef test_b(): pass\n\
               @pytest.mark.xfail\ndef test_c(): pass\ndef test_d():\n    pytest.skip('later')\n\
               # pyright: ignore\nx = 1  # pragma: no cover\ny = 2  # type: ignore[attr-defined]\n";
    assert_eq!(
        found(&[("test/a.py", src)]),
        [
            "test/a.py:no-cover@10:low",
            "test/a.py:pyright-ignore@9:low",
            "test/a.py:test-skip@1:low",
            "test/a.py:test-skip@3:low",
            "test/a.py:test-skip@8:low",
            "test/a.py:test-xfail@5:low",
            "test/a.py:type-ignore@11:low",
        ]
    );
}

#[test]
fn python_near_misses_are_not_hatches() {
    let src = "@pytest.mark.skipif(sys.platform == 'win32', reason='x')\ndef test_a(): pass\n\
               def f():\n    \"\"\"Add # noqa to silence; # type: ignore too.\"\"\"\n    return '# noqa'\n";
    assert!(found(&[("test/a.py", src)]).is_empty());
}

#[test]
fn julia_skips_and_broken_tests() {
    let src = "@test_skip 1 == 2\n@test_broken f()\n@test g()\ns = \"@test_skip\"\n";
    assert_eq!(found(&[("test/a.jl", src)]), ["test/a.jl:test-broken@2:low", "test/a.jl:test-skip@1:low"]);
}

#[test]
fn a_shellcheck_suppression_counts_in_a_comment_not_in_an_echo() {
    let src = "# shellcheck disable=SC2086\necho \"# shellcheck disable=SC1\"\n";
    assert_eq!(found(&[("a.sh", src)]), ["a.sh:shellcheck-disable@1:low"]);
}

#[test]
fn one_finding_per_line_and_kind() {
    assert_eq!(found(&[("a.ts", "let a: any = b as any;\n")]), ["a.ts:any@1:low"]);
}

#[test]
fn ignored_kinds_are_not_counted_and_unknown_kinds_are_refused() {
    let got = run(&EscapeHatches, &[("a.ts", "let a: any;\n// @ts-ignore\n")], json!({"ignore": ["any"]}));
    assert_eq!(summary(&got), ["a.ts:ts-ignore@2:medium"]);
    let refuse = |v: Value| EscapeHatches.validate(v.as_object().unwrap());
    assert!(refuse(json!({"ignore": ["anything"]})).is_err());
    assert!(refuse(json!({"ignore": "any"})).is_err());
    assert_eq!(refuse(json!({"ignores": []})), Err("ignores: unknown setting".to_owned()));
}

#[test]
fn the_key_is_the_kind_and_the_message_says_what_it_does() {
    let f = run(&EscapeHatches, &[("a.py", "x = 1  # noqa\n")], json!({}));
    assert_eq!((f[0].check.as_str(), f[0].key.as_str()), ("escape-hatches", "noqa-bare"));
    assert!(f[0].message.contains("every rule"));
}

#[test]
fn a_skip_object_outside_a_test_call_and_a_conditional_pytest_skip_are_not_hatches() {
    // the second pilot's cases (#117), beside the skips they resemble.
    let lib = "export function cols(h) { return h.length ? { m: 0 } : { skip: true }; }\n";
    let js = "test('a', { skip: true }, f);\ndescribe.only('b', { skip: true }, f);\nt.test('c', { skip: true }, f);\nrun({ skip: true });\n";
    let py = "def test_a() -> None:\n    if 1 + 1 == 3:\n        pytest.skip(\"never\")\n    assert 1 + 1 == 2\n\n\
              def test_b():\n    try:\n        import x\n    except ImportError:\n        pytest.skip('no x')\n\n\
              def test_c():\n    pytest.skip('always')\n";
    assert_eq!(
        found(&[("lib/owners.mjs", lib), ("a.test.mjs", js), ("test/a.py", py)]),
        [
            "a.test.mjs:test-only@2:high",
            "a.test.mjs:test-skip@1:low",
            "a.test.mjs:test-skip@2:low",
            "a.test.mjs:test-skip@3:low",
            "test/a.py:test-skip@13:low",
        ]
    );
}
