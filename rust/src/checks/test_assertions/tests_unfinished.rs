//! JavaScript and TypeScript assertions written and never made (#219).
use serde_json::json;

use super::*;
use crate::checks::test_count::harness::{findings, keys};

const NOTHING: [&str; 0] = [];
const UNFINISHED: [&str; 1] = ["a.test.ts:unfinished:x"];

fn found(text: &str) -> Vec<String> {
    keys(&findings(&TestAssertions, json!({}), &[("a.test.ts", text)]))
}

/// A test with `body` in it, in a file that uses `expect` as a runner's.
fn test(body: &str) -> Vec<String> {
    found(&format!("it(\"y\", () => {{ expect(f()).toBe(1); }});\nit(\"x\", async () => {{\n{body}\n}});\n"))
}

#[test]
fn an_expect_that_stops_short_is_reported() {
    for body in [
        "expect(hasClass(div, \"a b\"));",
        "expect(items.every((i) => i.type === \"group\"))",
        "expect(save).toHaveBeenCalled;",
        "expect(run())\n  .toStrictEqual\n",
        "expect(run()).not;",
        "expect(run()).not.toThrow;",
        "expect(run()).resolves.toBe;",
        "expect<string>(run());",
        "expect.soft(run());",
        "await expect(page.locator(\"a\"));",
        "await expect(run()).rejects;",
        "expect(a).toBe(1); expect(b);",
        "for (const r of rs) { expect(r()); }",
    ] {
        assert_eq!(test(body), UNFINISHED, "{body}");
    }
}

#[test]
fn an_assertion_that_is_made_passes() {
    for body in [
        "expect(save).toHaveBeenCalled();",
        // chai's, made when read.
        "expect(run()).to.be.true;",
        "expect(save).called;",
        "expect(save).to.have.been.calledOnce;",
        "expect(run()).to.not.exist;",
        "const later = expect(run()); later.toBe(1);",
        "check(expect(run()));",
        "return expect(run()).toBe(1);",
        "expect(a).toBe(1); a.toString;",
        "expect(a).toBe(1); request(app).expect(200);",
    ] {
        assert_eq!(test(body), NOTHING, "{body}");
    }
}

#[test]
fn an_expect_that_asserts_by_itself_passes() {
    let uses = "it(\"x\", () => { expect(run(), 0); expect(ok()); });\n";
    for head in [
        "function expect(got, want) { assert.equal(got.status, want); }\n",
        "const expect = (got, want) => assert.equal(got, want);\n",
        "function expect(got) { return check(got).toBe(1); }\nit(\"z\", () => { expect(a()).b(); });\n",
        // Nothing in the file goes on after it: whose it is cannot be told.
        "import { expect } from \"./helpers\";\n",
        "",
    ] {
        assert_eq!(found(&format!("{head}{uses}")), NOTHING, "{head}");
    }
}

#[test]
fn it_is_named_where_it_stands_before_an_assertion_nobody_waits_for() {
    let text = "it(\"x\", () => {\n  expect(a()).rejects.toThrow();\n  expect(b());\n});\n";
    let found = findings(&TestAssertions, json!({}), &[("a.test.ts", text)]);
    let [one] = found.as_slice() else { panic!("{found:?}") };
    assert_eq!((one.rule.as_str(), one.severity, one.line), ("unfinished", Severity::Medium, 3));
    assert!(one.message.contains("`expect(b())`"), "{}", one.message);
}
