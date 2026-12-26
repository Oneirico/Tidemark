//! A test that calls its file's own async helper and does not wait (#225).
use serde_json::json;

use super::*;
use crate::checks::test_count::harness::{findings, keys};

const NOTHING: [&str; 0] = [];
const JS: [&str; 1] = ["a.test.ts:unawaited:x"];
const PY: [&str; 1] = ["test_a.py:unawaited:test_a"];

fn found(file: &str, text: &str) -> Vec<String> {
    keys(&findings(&TestAssertions, json!({}), &[(file, text)]))
}

fn js(head: &str, body: &str) -> Vec<String> {
    found("a.test.ts", &format!("{head}\nit(\"x\", async () => {{\n{body}\n}});\n"))
}

const HELPER: &str = "async function saved(id) { const r = await load(id); expect(r.ok).toBe(1); }";

#[test]
fn a_javascript_test_that_does_not_wait_for_its_async_helper_is_reported() {
    for (head, body) in [
        (HELPER, "saved(1);"),
        (HELPER, "expect(a).toBe(2); saved(1);"),
        (HELPER, "for (const id of ids) { saved(id); }"),
        (HELPER, "saved(() => { t.name = 2; });"),
        ("const saved = async (id) => { expect(await load(id)).toBe(1); };", "saved(1);"),
        ("const saved = async function (id: number) { expect(await load(id)).toBe(1); };", "saved(1);"),
        // Asserts through another helper.
        ("const ok = (r) => expect(r).toBe(1);\nasync function saved(id) { ok(await load(id)); }", "saved(1);"),
        ("", "const saved = async () => { expect(await load()).toBe(1); };\nsaved();"),
    ] {
        assert_eq!(js(head, body), JS, "{head} {body}");
    }
}

#[test]
fn a_javascript_helper_the_test_waits_for_passes() {
    for (head, body) in [
        (HELPER, "await saved(1);"),
        (HELPER, "return saved(1);"),
        (HELPER, "await Promise.all([saved(1), saved(2)]);"),
        (HELPER, "await Promise.all(ids.map((id) => saved(id)));"),
        (HELPER, "const p = saved(1); go(); await p;"),
        (HELPER, "void saved(1);"),
        (HELPER, "saved(1).then(next);"),
        ("function saved(id) { expect(load(id)).toBe(1); }", "saved(1);"),
        // One of the name is not async: which is meant is not read.
        (HELPER, "const saved = (id) => expect(load(id)).toBe(1);\nsaved(1);"),
        (HELPER, "ids.forEach((saved) => { saved(1); }); expect(a).toBe(2);"),
        (HELPER, "const { saved } = tools(); saved(1);"),
        // It asserts nothing: starting work and going on is no fault.
        ("async function start() { await go(); }", "start(); expect(a).toBe(2);"),
    ] {
        assert_eq!(js(head, body), NOTHING, "{head} {body}");
    }
    let told = "async function saved(done) { expect(await load()).toBe(1); done(); }\nit(\"x\", (done) => { saved(done); });\n";
    assert_eq!(found("a.test.ts", told), NOTHING);
}

const PYTHON: &str = "async def saved(i):\n    assert (await load(i)).ok\n\n";

#[test]
fn a_python_test_that_does_not_await_its_async_helper_is_reported() {
    let method = "class TestA:\n    async def _saved(self):\n        assert await load()\n    async def test_a(self):\n        self._saved()\n";
    for text in [
        format!("{PYTHON}async def test_a():\n    saved(1)\n"),
        format!("{PYTHON}def test_a():\n    assert x == 1\n    saved(1)\n"),
        method.to_owned(),
    ] {
        assert_eq!(found("test_a.py", &text), PY, "{text}");
    }
}

#[test]
fn a_python_helper_something_runs_passes() {
    for text in [
        format!("{PYTHON}async def test_a():\n    await saved(1)\n"),
        format!("{PYTHON}def test_a():\n    asyncio.run(saved(1))\n"),
        format!("{PYTHON}async def test_a():\n    t = saved(1)\n    await t\n"),
        format!("{PYTHON}async def test_a(saved):\n    saved(1)\n    assert x == 1\n"),
        format!("@async_to_sync\n{PYTHON}def test_a():\n    saved(1)\n"),
        "def saved(i):\n    assert load(i).ok\n\ndef test_a():\n    saved(1)\n".to_owned(),
    ] {
        assert_eq!(found("test_a.py", &text), NOTHING, "{text}");
    }
}
