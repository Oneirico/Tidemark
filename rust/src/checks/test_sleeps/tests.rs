use serde_json::json;

use super::*;
use crate::checks::test_count::harness::{findings, keys};

fn found(files: &[(&str, &str)]) -> Vec<String> {
    keys(&findings(&TestSleeps, json!({}), files))
}

#[test]
fn fixed_waits_in_every_language_and_a_zero_yield_and_runtime_code_are_not() {
    // The JavaScript's case (#41). Its key for the promise stopped one
    // parenthesis short, where its pattern ended; the tree keys the whole
    // expression.
    let ts = [
        "afterEach(async () => { await new Promise((r) => setTimeout(r, 150)); });",
        r#"test("t", async () => { await page.waitForTimeout(900); await new Promise((r) => setTimeout(r, 0)); await once(ee, "done"); });"#,
    ]
    .join("\n");
    let all = findings(
        &TestSleeps,
        json!({}),
        &[
            ("test/a.test.ts", &ts),
            ("tests/test_a.py", "async def test_t():\n    time.sleep(0.5)\n    await asyncio.sleep(0)\n"),
            ("test/runtests.jl", "sleep(2)\n@test done()\n"),
            ("src/retry.ts", "await new Promise((r) => setTimeout(r, 1000));\n"),
        ],
    );
    assert_eq!(
        keys(&all),
        [
            "test/a.test.ts:fixed-sleep:new Promise((r) => setTimeout(r, 150))",
            "test/a.test.ts:fixed-sleep:waitForTimeout(900)",
            "test/runtests.jl:fixed-sleep:sleep(2)",
            "tests/test_a.py:fixed-sleep:time.sleep(0.5)",
        ]
    );
    assert!(all.iter().all(|f| f.severity == Severity::Low));
    let line = |file: &str| all.iter().find(|f| f.file == file).map(|f| f.line);
    assert_eq!(
        (line("test/a.test.ts"), line("tests/test_a.py"), line("test/runtests.jl")),
        (Some(1), Some(2), Some(1))
    );
}

#[test]
fn every_javascript_form_and_typescript_grammar() {
    let text = "it('a', async () => {\n  await new Promise(resolve => setTimeout(resolve, DELAY));\n  await sleep(100);\n  await delay(cfg.wait);\n  await setTimeout(50);\n});\n";
    for path in ["a.test.js", "a.test.ts", "a.test.tsx"] {
        assert_eq!(
            found(&[(path, text)]),
            [
                format!("{path}:fixed-sleep:delay(cfg.wait)"),
                format!("{path}:fixed-sleep:new Promise(resolve => setTimeout(resolve, DELAY))"),
                format!("{path}:fixed-sleep:setTimeout(50)"),
                format!("{path}:fixed-sleep:sleep(100)"),
            ]
        );
    }
}

#[test]
fn the_nearest_false_positives_are_not_sleeps() {
    let js = [
        "it('a', async () => {",
        "  await sleep(0);",
        "  setTimeout(() => done(), 100);",
        "  await new Promise((r) => setTimeout(other, 100));",
        "  await delay(() => f());",
        "  const s = 'sleep(100)';",
        "  // await sleep(100);",
        "});",
    ]
    .join("\n");
    let py = "def test_a():\n    time.sleep(0)\n    asleep(5)\n    # time.sleep(1)\n    s = 'sleep(1)'\n";
    let jl = "sleep(0)\nsleep(0.0)\n# sleep(2)\n";
    assert!(found(&[("a.test.js", &js), ("test_a.py", py), ("test/runtests.jl", jl)]).is_empty());
}

#[test]
fn settings_are_refused_by_name() {
    let mut s = serde_json::Map::new();
    s.insert("max".into(), json!(1));
    assert_eq!(TestSleeps.validate(&s), Err("max: unknown setting".to_owned()));
}
