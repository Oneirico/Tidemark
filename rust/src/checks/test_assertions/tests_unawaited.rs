//! JavaScript and TypeScript assertions the test does not wait for (#213).
use serde_json::json;

use super::*;
use crate::checks::test_count::harness::{findings, keys};

const NOTHING: [&str; 0] = [];
const UNAWAITED: [&str; 1] = ["a.test.ts:unawaited:x"];

fn found(text: &str) -> Vec<String> {
    keys(&findings(&TestAssertions, json!({}), &[("a.test.ts", text)]))
}

fn test(body: &str) -> Vec<String> {
    found(&format!("it(\"x\", async () => {{\n{body}\n}});\n"))
}

/// A Playwright test with `body` in it, `head` before it.
fn page(head: &str, body: &str) -> Vec<String> {
    found(&format!("{head}\ntest(\"x\", async ({{ page }}) => {{\n{body}\n}});\n"))
}

const PLAYWRIGHT: &str = "import { test, expect } from \"@playwright/test\";";

#[test]
fn a_promise_that_asserts_and_nobody_waits_for_is_reported() {
    for body in [
        "expect(run()).rejects.toThrow(\"x\");",
        "expect(run()).resolves.toBe(1)",
        "expect(run()).resolves.not.toBe(1);",
        "expect(run())\n  .rejects\n  .toThrow();",
        "expect.poll(() => count()).toBe(3);",
        "assert.rejects(run(), /x/);",
        "assert.strict.rejects(run());",
        "assert.doesNotReject(run);",
        "for (const r of rs) { expect(r()).rejects.toThrow(); }",
        "if (a) expect(run()).rejects.toThrow();",
        "await act(() => { expect(run()).rejects.toThrow(); });",
        // One among others that hold it to account: the other half is unread.
        "expect(a).toBe(1); expect(run()).rejects.toThrow();",
        "try { expect(run()).rejects.toThrow(); } catch {}",
    ] {
        assert_eq!(test(body), UNAWAITED, "{body}");
    }
}

#[test]
fn a_promise_something_waits_for_passes() {
    for body in [
        "await expect(run()).rejects.toThrow();",
        "return expect(run()).rejects.toThrow();",
        "const later = expect(run()).rejects.toThrow(); await go(); await later;",
        "let later; later = expect(run()).rejects.toThrow(); await later;",
        "await Promise.all([expect(a()).rejects.toThrow(), assert.rejects(b())]);",
        "await wrap(() => expect(run()).rejects.toThrow());",
        "void expect(run()).rejects.toThrow();",
        "expect(run()).rejects.toThrow().then(done);",
        "expect(run()).resolves.toBe(1).catch(done);",
        "assert.rejects(run()).finally(done);",
        "await assert.rejects(run());",
        "expect(run()).toBe(1);",
        "assert.throws(run);",
        "assert.equal(a, b);",
        "expect(answer.resolves).toBe(true);",
        // Not the runner's `expect`, nor Node's `assert`.
        "expect(1).toBe(1); queue.rejects(job);",
    ] {
        assert_eq!(test(body), NOTHING, "{body}");
    }
    assert_eq!(found("it(\"x\", () => expect(run()).rejects.toThrow());\n"), NOTHING);
}

#[test]
fn playwrights_assertions_are_promises_the_same_names_elsewhere_are_not() {
    let bare = "expect(page.getByText(\"a\")).toBeVisible();";
    for head in [
        PLAYWRIGHT,
        "import { expect, test as base } from \"playwright/test\";",
        "const { test, expect } = require(\"@playwright/test\");",
        "import { test, expect } from \"./fixtures\";",
        "import { test, expect } from \"@/e2e/fixtures\";",
    ] {
        assert_eq!(page(head, bare), UNAWAITED, "{head}");
        assert_eq!(page(head, &format!("await {bare}")), NOTHING, "{head}");
    }
    for body in [
        "expect(page).not.toHaveURL(/login/);",
        "expect.soft(page.locator(\"a\")).toHaveText(\"b\");",
        "expect(async () => { await go(); }).toPass();",
    ] {
        assert_eq!(page(PLAYWRIGHT, body), UNAWAITED, "{body}");
    }
    for body in ["expect(await page.title()).toBe(\"a\");", "expect(names).toHaveLength(2);"] {
        assert_eq!(page(PLAYWRIGHT, body), NOTHING, "{body}");
    }
    // jest-dom's, decided at once.
    for head in [
        "import { expect, it } from \"vitest\";",
        "import { render } from \"@testing-library/react\";",
        "import { render } from \"./fixtures\";",
        "import { expect as other } from \"@playwright/test\";",
    ] {
        assert_eq!(page(head, bare), NOTHING, "{head}");
    }
    let no_page = "import { expect } from \"./setup\";\nit(\"x\", () => { expect(button).toBeVisible(); });\n";
    assert_eq!(found(no_page), NOTHING);
}

#[test]
fn it_is_named_where_it_stands_once_a_test() {
    let text = "it(\"x\", () => {\n  expect(a()).rejects.toThrow();\n  expect(b()).rejects.toThrow();\n});\n";
    let found = findings(&TestAssertions, json!({}), &[("a.test.ts", text)]);
    let [one] = found.as_slice() else { panic!("{found:?}") };
    assert_eq!((one.severity, one.line), (Severity::Medium, 2));
    assert!(one.message.contains("expect(a()).rejects.toThrow()"), "{}", one.message);
}
