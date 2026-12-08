use serde_json::json;

use super::*;
use crate::checks::test_count::harness::{findings, keys};

fn found(settings: Value, files: &[(&str, &str)]) -> Vec<String> {
    keys(&findings(&PropertyRuns, settings, files))
}

#[test]
fn a_count_below_the_floor_is_found_in_each_library() {
    let ts = [
        "import fc from 'fast-check';",
        "test('round trip', () => {",
        "  fc.assert(fc.property(fc.string(), (d) => decode(encode(d)) === d), { numRuns: 5 });",
        "});",
        "fc.configureGlobal({ 'numRuns': 1e1 });",
    ]
    .join("\n");
    let py = [
        "from hypothesis import given, settings, strategies as st",
        "",
        "@settings(max_examples=5)",
        "@given(st.text())",
        "def test_round_trip(s):",
        "    assert decode(encode(s)) == s",
        "",
        "def test_inline():",
        "    @hypothesis.settings(deadline=None, max_examples=1_0)",
        "    @given(st.integers())",
        "    def inner(n):",
        "        assert n + 0 == n",
        "    inner()",
    ]
    .join("\n");
    let rs = [
        "proptest! {",
        "    #![proptest_config(ProptestConfig::with_cases(10))]",
        "    #[test]",
        "    fn in_the_block(n in 0u8..) { prop_assert!(n < 255 || n == 255); }",
        "}",
        "#[proptest(cases = 8)]",
        "#[test]",
        "fn by_attribute(n: u8) { prop_assert!(f(n)); }",
        "#[test]",
        "fn by_hand() {",
        "    let config = ProptestConfig { cases: 16u32, ..ProptestConfig::default() };",
        "    let mut runner = TestRunner::new(proptest::test_runner::Config::with_cases(32));",
        "}",
    ]
    .join("\n");
    let all = findings(
        &PropertyRuns,
        json!({}),
        &[("a.property.test.ts", &ts), ("tests/test_a.py", &py), ("tests/props.rs", &rs)],
    );
    assert_eq!(
        keys(&all),
        [
            "a.property.test.ts:few-runs:numRuns",
            "a.property.test.ts:few-runs:round trip",
            "tests/props.rs:few-runs:by_attribute",
            "tests/props.rs:few-runs:by_hand",
            "tests/props.rs:few-runs:by_hand",
            "tests/props.rs:few-runs:with_cases",
            "tests/test_a.py:few-runs:test_inline",
            "tests/test_a.py:few-runs:test_round_trip",
        ]
    );
    assert!(all.iter().all(|f| f.severity == Severity::Medium));
    let line = |key: &str| all.iter().find(|f| f.key == key).map(|f| f.line);
    assert_eq!((line("round trip"), line("test_round_trip")), (Some(3), Some(3)));
    let message = all.iter().find(|f| f.key == "test_round_trip").map(|f| f.message.as_str());
    assert!(message.is_some_and(|m| m.starts_with("max_examples is 5, below the floor of 100")), "{message:?}");
}

#[test]
fn the_nearest_misses_pass() {
    let ts = [
        // Set where the suite runs.
        "test('from the environment', () => { fc.assert(p, { numRuns: Number(process.env.RUNS) }); });",
        "fc.configureGlobal({ numRuns: process.env.CI ? 1000 : 50 });",
        // At the floor, above it, or the library's default.
        "test('at the floor', () => { fc.assert(p, { numRuns: 100 }); });",
        "test('above', () => { fc.assert(p, { numRuns: 1_000 }); });",
        "test('default', () => { fc.assert(p); });",
        // Another library's option of another name.
        "test('other', () => { run({ runs: 3, retries: 2 }); });",
    ]
    .join("\n");
    let py = [
        // A profile is chosen by name where the suite runs.
        "settings.register_profile('dev', max_examples=10)",
        "settings.load_profile(os.getenv('PROFILE', 'dev'))",
        "@settings(max_examples=500)",
        "def test_many(s):",
        "    assert s",
        "def test_unrelated():",
        "    assert configure(max_examples=5)",
    ]
    .join("\n");
    let rs = [
        "#[test]",
        "fn counts() {",
        "    let suite = Suite { cases: 3 };",
        "    assert_eq!(suite.cases, 3);",
        "    assert_eq!(with_cases(n), 5);",
        "    let config = ProptestConfig::with_cases(256);",
        "}",
    ]
    .join("\n");
    let files = [("a.property.test.ts", ts.as_str()), ("tests/test_a.py", &py), ("tests/props.rs", &rs)];
    assert_eq!(found(json!({}), &files), Vec::<String>::new());
    // Runtime code is not a test, whatever it sets.
    assert!(found(json!({}), &[("src/fuzz.ts", "fc.assert(p, { numRuns: 5 });\n")]).is_empty());
}

#[test]
fn the_floor_is_a_setting_and_the_key_does_not_carry_the_count() {
    let at = |n: u32| format!("test('t', () => {{ fc.assert(p, {{ numRuns: {n} }}); }});\n");
    assert!(found(json!({ "minRuns": 10 }), &[("a.test.ts", &at(10))]).is_empty());
    assert_eq!(found(json!({ "minRuns": 10 }), &[("a.test.ts", &at(9))]), ["a.test.ts:few-runs:t"]);
    // Raising 5 to 50 keeps the finding the baseline already holds.
    assert_eq!(found(json!({}), &[("a.test.ts", &at(5))]), found(json!({}), &[("a.test.ts", &at(50))]));
}

#[test]
fn a_count_is_read_as_written() {
    assert_eq!(count("5"), Some(5));
    assert_eq!(count("1_000"), Some(1000));
    assert_eq!(count("100u32"), Some(100));
    assert_eq!(count("1e3"), Some(1000));
    assert_eq!(count("0x10"), None);
    assert_eq!(count("2.5"), None);
}

#[test]
fn settings_are_checked_by_name_and_type() {
    let check = |v: Value| PropertyRuns.validate(v.as_object().unwrap());
    assert_eq!(check(json!({ "minRuns": 50 })), Ok(()));
    assert!(check(json!({ "minRuns": 0 })).is_err());
    assert!(check(json!({ "minRuns": "100" })).is_err());
    assert_eq!(check(json!({ "min_runs": 50 })), Err("min_runs: unknown setting".to_owned()));
}
