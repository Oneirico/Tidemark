//! JavaScript and TypeScript tests whose `try` swallows every assertion (#184).
use serde_json::json;

use super::*;
use crate::checks::test_count::harness::{findings, keys};

const NOTHING: [&str; 0] = [];
const VITEST: &str = "import { expect, it } from \"vitest\";\n";

fn found(text: &str) -> Vec<String> {
    keys(&findings(&TestAssertions, json!({}), &[("a.test.ts", text)]))
}

/// A Vitest test with `body` in it.
fn test(body: &str) -> Vec<String> {
    found(&format!("{VITEST}it(\"x\", async () => {{\n{body}\n}});\n"))
}

/// A test whose `try` holds an assertion, with `clauses` after the block.
fn tried(clauses: &str) -> Vec<String> {
    test(&format!("try {{ const r = run(); expect(r).toBe(1); }} {clauses}"))
}

const CAUGHT: [&str; 1] = ["a.test.ts:caught:x"];

#[test]
fn a_test_whose_every_assertion_is_swallowed_is_caught() {
    for clauses in [
        "catch {}",
        "catch (e) { console.log(e); }",
        "catch (e) { /* no permission */ }",
        "catch (e) { logger.error(e); return; }",
        "catch (e) { logFailure(String(e)); }",
        "catch (e) { expect(true).toBe(true); }",
        "catch (e) { assert.ok( true ); }",
        "catch {} finally { close(); }",
        "catch (e) { const seen = []; seen.push(e); }",
        "catch (e) { seen.push(e); } const seen = []; console.log(seen); logger.warn(seen);",
        // A failure shown as a skip never turns the run red.
        "catch (e) { ctx.skip(); }",
    ] {
        assert_eq!(tried(clauses), CAUGHT, "{clauses}");
    }
    for body in [
        "for (const x of xs) { try { expect(f(x)).toBe(1); } catch { continue; } }",
        "try { try { expect(f()).toBe(1); } finally { close(); } } catch {}",
        "try { expect(f()).toBe(1); throw new Error('no'); } catch {}",
        "try { await expect(f()).rejects.toThrow('x'); } catch {}",
        "try { f(); expect.unreachable('should have thrown'); } catch {}",
        "check(property(ints, (n) => { try { expect(f(n)).toBe(1); } catch {} }));",
    ] {
        assert_eq!(test(body), CAUGHT, "{body}");
    }
    let text = format!("{VITEST}it(\"x\", () => {{ try {{ expect(f()).toBe(1); }} catch {{}} }});\n");
    let found = findings(&TestAssertions, json!({}), &[("a.test.ts", &text)]);
    assert_eq!(found.first().map(|f| (f.severity, f.line)), Some((Severity::Medium, 2)));
}

#[test]
fn a_handler_that_can_fail_the_test_passes() {
    for clauses in [
        "catch (e) { throw e; }",
        "catch (e) { if (e.code !== 'EPERM') { throw e; } }",
        "catch (e) { throw new Error('run', { cause: e }); }",
        "catch (e) { expect(e).toBeInstanceOf(TypeError); }",
        "catch (e) { expect(e.message).toContain('refused'); }",
        "catch (e) { expect(true).toBe(false); }",
        "catch (e) { expect.fail(String(e)); }",
        "catch (e) { assert.fail(e); }",
        "catch (e) { fail(e); }",
        "catch (e) { helpers.failWith(e); }",
        "catch (e) { rethrow(e); }",
        "catch (e) { await assertRefused(e); }",
        "catch (e) { process.exit(1); }",
        "catch (e) { process.exitCode = 1; }",
        "catch (e) { return Promise.reject(e); }",
        // Not a handler.
        "finally { close(); }",
    ] {
        assert_eq!(tried(clauses), NOTHING, "{clauses}");
    }
}

#[test]
fn a_failure_looked_at_later_passes() {
    for clauses in [
        "catch {} expect(done).toBe(true);",
        "catch {} finally { expect(closed).toBe(true); }",
        "catch (e) { failed = e; } if (failed) throw failed;",
        "catch (e) { error = e; } expect(error).toBeUndefined();",
        // A function given what the handler kept may throw it.
        "catch (e) { seen.push(e); } const seen = []; report(seen);",
        "catch (e) { first = e; } let first; if (first) helpers.raise(first);",
        // What the file holds, an `afterAll` may assert on.
        "catch (e) { errors.push(e); }",
        "catch (e) { failed = true; }",
        "catch (e) { failures++; }",
        "catch (e) { this.error = e; }",
    ] {
        assert_eq!(tried(clauses), NOTHING, "{clauses}");
    }
    for body in [
        "expect.assertions(1); try { expect(f()).toBe(1); } catch {}",
        "expect.hasAssertions(); try { expect(f()).toBe(1); } catch {}",
        "try { expect.assertions(1); expect(f()).toBe(1); } catch {}",
        "try { expect(f()).toBe(1); } catch {} await waitFor(() => ready());",
        "try { expect(f()).toBe(1); } catch {} screen.getByText('Saved');",
        "try { expect(f()).toBe(1); } catch {} return settled();",
    ] {
        assert_eq!(test(body), NOTHING, "{body}");
    }
}

#[test]
fn an_assertion_no_try_stops_passes() {
    for body in [
        // Recorded, not thrown.
        "try { expect.soft(f()).toBe(1); } catch {}",
        "try { await expect(f()).toBe(1); expect.soft(g()).toBe(1); } catch {}",
        // Fails after the `try` is left.
        "try { return expect(f()).rejects.toThrow('x'); } catch {}",
        // Runs elsewhere.
        "try { server.on('call', (r) => { expect(r).toBe(1); }); } catch {}",
        // Cypress queues its commands.
        "try { cy.get('a').should('exist'); } catch {}",
        // Tried again until it holds, or the test times out.
        "while (true) { try { expect(f()).toBe(1); break; } catch { await sleep(); } }",
        "for (;;) { try { expect(f()).toBe(1); break; } catch {} }",
        "do { try { expect(f()).toBe(1); ok = true; } catch {} } while (!ok);",
        // The function that swallows says so to its caller.
        "await until(() => { try { expect(f()).toBe(1); return true; } catch { return false; } });",
        "await poll((cb) => { try { expect(f()).toBe(1); cb(null); } catch (e) { console.log(e); } });",
    ] {
        assert_eq!(test(body), NOTHING, "{body}");
    }
    // Not caught, and not waited for either (#213).
    let floats = "try { expect(f()).resolves.toBe(1); } catch {}";
    assert_eq!(test(floats), ["a.test.ts:unawaited:x"]);
}

#[test]
fn a_test_that_waits_for_done_times_out_when_it_is_not_called() {
    let waits = |body: &str| found(&format!("{VITEST}it(\"x\", (done) => {{ {body} }});\n"));
    for body in [
        "try { expect(f()).toBe(1); done(); } catch (e) { console.log(e); }",
        "try { expect(f()).toBe(1); server.close(done); } catch (e) { console.log(e); }",
        "try { expect(f()).toBe(1); done(); } catch (e) { done(e); }",
        "try { expect(f()).toBe(1); done(); } catch (e) { done.fail(e); }",
        "on((r) => { try { expect(r).toBe(1); done(); } catch (e) { done(e); } });",
    ] {
        assert_eq!(waits(body), NOTHING, "{body}");
    }
    for body in [
        "try { expect(f()).toBe(1); done(); } catch (e) { done(); }",
        "try { expect(f()).toBe(1); } catch {} finally { done(); }",
        "on((r) => { try { expect(r).toBe(1); } catch {} done(); });",
    ] {
        assert_eq!(waits(body), CAUGHT, "{body}");
    }
    let promise = "await new Promise((resolve, reject) => { on((r) => { try { expect(r).toBe(1); resolve(); } catch (e) { reject(e); } }); });";
    assert_eq!(test(promise), NOTHING);
    assert_eq!(test(&promise.replace("reject(e);", "console.log(e);")), NOTHING);
    assert_eq!(test(&promise.replace("reject(e);", "resolve();")), CAUGHT);
}

#[test]
fn only_an_assertion_known_to_throw_is_swallowed() {
    let test = "it(\"x\", () => { try { expect(f()).toBe(1); } catch {} });\n";
    // Jasmine's global `expect` records a failure; the file cannot tell it from Jest's.
    assert_eq!(found(test), NOTHING);
    for line in [
        "import { expect } from \"@playwright/test\";",
        "import { test as it, expect as expect } from \"./fixtures\";",
        "import expect from \"expect\";",
        "const { expect } = require(\"chai\");",
        "const expect = chai.expect;",
        "jest.mock(\"./db\");",
        "vi.useFakeTimers();",
    ] {
        assert_eq!(found(&format!("{line}\n{test}")), CAUGHT, "{line}");
    }
    let assert = "it(\"x\", () => { try { assert.equal(f(), 1); } catch {} });\n";
    assert_eq!(found(&format!("import assert from \"node:assert/strict\";\n{assert}")), CAUGHT);
    assert_eq!(found(&format!("import * as assert from \"assert\";\n{assert}")), CAUGHT);
    // Jest gives no `assert`, and QUnit's and AVA's own only record.
    assert_eq!(found(&format!("jest.mock(\"./db\");\n{assert}")), NOTHING);
    let own = assert.replace("() => {", "(assert) => {");
    assert_eq!(found(&format!("import assert from \"assert\";\n{own}")), NOTHING);
    assert_eq!(found(&assert.replace("() =>", "(t) =>").replace("assert.equal", "t.is")), NOTHING);
}

#[test]
fn a_test_is_reported_once_and_javascript_reads_the_same() {
    let trivial = "import { expect } from \"vitest\";\nit(\"x\", function () { try { expect(f()).toBeDefined(); } catch (e) {} });\n";
    assert_eq!(found(trivial), ["a.test.ts:trivial:x"]);
    let real = trivial.replace("toBeDefined()", "toBe(1)");
    for path in ["a.test.js", "a.test.tsx", "a.test.mjs"] {
        let found = keys(&findings(&TestAssertions, json!({}), &[(path, &real)]));
        assert_eq!(found, [format!("{path}:caught:x")]);
    }
}
