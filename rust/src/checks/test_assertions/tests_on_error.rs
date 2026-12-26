//! Tests that assert only when an error is thrown (#223).
use serde_json::json;

use super::*;
use crate::checks::test_count::harness::{findings, keys};

const NOTHING: [&str; 0] = [];

fn found(file: &str, text: &str) -> Vec<String> {
    keys(&findings(&TestAssertions, json!({}), &[(file, text)]))
}

fn js(body: &str) -> Vec<String> {
    found("a.test.ts", &format!("it(\"x\", async () => {{\n{body}\n}});\n"))
}

/// A Python test: `body`'s lines, one level in.
fn py(body: &str) -> Vec<String> {
    let lines: String = body.lines().map(|l| format!("    {l}\n")).collect();
    found("test_a.py", &format!("def test_a():\n{lines}"))
}

const JS: [&str; 1] = ["a.test.ts:on-error:x"];
const PY: [&str; 1] = ["test_a.py:on-error:test_a"];

#[test]
fn a_javascript_test_that_asserts_only_in_a_handler_is_reported() {
    for body in [
        "try { await save(bad); } catch (e) { expect(e.message).toBe(\"invalid\"); }",
        "try { save(bad); } catch (e) { expect(e).toBeInstanceOf(Bad); expect(e.code).toBe(4); }",
        "try { save(bad); } catch (e) { assert.equal(e.code, 4); } finally { close(); }",
        "await save(bad).catch((e) => { expect(e.message).toBe(\"invalid\"); });",
        "return save(bad).catch((e) => expect(e.message).toBe(\"invalid\"));",
        // What a mock throws is what is tested, and fails nothing.
        "const get = vi.fn(() => { throw new Error(\"no\"); });\ntry { load(get); } catch (e) { expect(e.message).toBe(\"no\"); }",
        "api.get.mockImplementation(() => { throw new Error(\"no\"); });\ntry { load(); } catch (e) { expect(e.message).toBe(\"no\"); }",
        "const get = vi.fn(() => Promise.reject(new Error(\"no\")));\ntry { await load(get); } catch (e) { expect(e.message).toBe(\"no\"); }",
        "const get = () => { throw new Error(\"no\"); };\ntry { load(get); } catch (e) { expect(e.message).toBe(\"no\"); }",
    ] {
        assert_eq!(js(body), JS, "{body}");
    }
}

#[test]
fn a_javascript_test_that_fails_when_nothing_is_thrown_passes() {
    let handler = "catch (e) { expect(e.message).toBe(\"invalid\"); }";
    for body in [
        format!("try {{ save(bad); fail(\"no error\"); }} {handler}"),
        format!("try {{ save(bad); throw new Error(\"no error\"); }} {handler}"),
        format!("try {{ save(bad); expect.unreachable(); }} {handler}"),
        format!("try {{ expect(save(bad)).toBe(1); }} {handler}"),
        format!("expect.assertions(1);\ntry {{ save(bad); }} {handler}"),
        format!("try {{ save(bad); }} {handler}\nexpect(saved).toBe(0);"),
        format!("try {{ save(bad); }} {handler}\nawait screen.findByText(\"no\");"),
        "let thrown;\ntry { save(bad); } catch (e) { thrown = e; }\nexpect(thrown.message).toBe(\"invalid\");"
            .to_owned(),
        "await save(bad).then(() => { throw new Error(\"no error\"); }).catch((e) => { expect(e.code).toBe(4); });"
            .to_owned(),
        "await new Promise((resolve) => { save(bad).catch((e) => { expect(e.code).toBe(4); resolve(); }); });"
            .to_owned(),
        "return save(bad).then(Promise.reject).catch((e) => { assert.equal(e.code, 4); });".to_owned(),
        "return save(bad).then(Promise.reject.bind(Promise)).catch((e) => { assert.equal(e.code, 4); });".to_owned(),
        "return save(bad).then(() => Promise.reject(new Error(\"no error\"))).catch((e) => { assert.equal(e.code, 4); });"
            .to_owned(),
        // Over many inputs, some may throw nothing.
        "for (const x of xs) { try { save(x); } catch (e) { expect(e.code).toBe(4); } }".to_owned(),
        "for (const x of xs) { await save(x).catch((e) => { assert.ok(e instanceof Bad); }); }".to_owned(),
        "xs.forEach((x) => { try { save(x); } catch (e) { expect(e.code).toBe(4); } });".to_owned(),
        // Nothing thrown is the good case.
        "try { save(good); } catch (e) { expect(e).toBeFalsy(); }".to_owned(),
        "try { save(good); } catch (e) { expect(e).toBeUndefined(); }".to_owned(),
        "try { save(good); } catch (e) { expect(false).toBe(true); }".to_owned(),
        "try { save(good); } catch (e) { expect(e.code).not.toBe(4); }".to_owned(),
        "try { save(good); } catch (e) { assert.fail(e); }".to_owned(),
        "try { save(good); } catch (e) { assert.notEqual(e.code, 4); }".to_owned(),
    ] {
        assert_eq!(js(&body), NOTHING, "{body}");
    }
    let counted = "beforeEach(() => { expect.hasAssertions(); });\nit(\"x\", () => { try { f(); } catch (e) { expect(e.code).toBe(4); } });\n";
    assert_eq!(found("a.test.ts", counted), NOTHING);
    let told = "it(\"x\", (done) => { try { f(); } catch (e) { expect(e.code).toBe(4); done(); } });\n";
    assert_eq!(found("a.test.ts", told), NOTHING);
}

#[test]
fn a_python_test_that_asserts_only_in_a_handler_is_reported() {
    for body in [
        "try:\n    save(bad)\nexcept ValueError as e:\n    assert 'invalid' in str(e)",
        "try:\n    save(bad)\nexcept ValueError as e:\n    self.assertEqual(e.code, 4)",
        "try:\n    save(bad)\nexcept OSError:\n    pass\nexcept Exception as e:\n    assert str(e)\nfinally:\n    close()",
        "def get():\n    raise ValueError('no')\ntry:\n    load(get)\nexcept ValueError as e:\n    assert str(e) == 'no'",
        // Raised again in the handler, which did not run either.
        "try:\n    save(bad)\nexcept ValueError as e:\n    assert e.code == 4\n    raise",
    ] {
        assert_eq!(py(body), PY, "{body}");
    }
}

#[test]
fn a_python_test_that_fails_when_nothing_is_raised_passes() {
    let handler = "except ValueError as e:\n    assert 'invalid' in str(e)";
    for body in [
        format!("try:\n    save(bad)\n    pytest.fail('no error')\n{handler}"),
        format!("try:\n    save(bad)\n    raise AssertionError('no error')\n{handler}"),
        format!("try:\n    save(bad)\n    assert False\n{handler}"),
        format!("try:\n    save(bad)\n{handler}\nelse:\n    assert False"),
        format!("try:\n    save(bad)\n{handler}\nelse:\n    raise AssertionError"),
        format!("try:\n    save(bad)\n{handler}\nassert saved == 0"),
        "raised = False\ntry:\n    save(bad)\nexcept ValueError:\n    raised = True\nassert raised".to_owned(),
        "with pytest.raises(ValueError):\n    save(bad)".to_owned(),
        "for x in xs:\n    try:\n        save(x)\n    except ValueError as e:\n        assert e.code == 4".to_owned(),
        "try:\n    import yaml\n    pytest.skip('installed')\nexcept ImportError:\n    assert save() == 1".to_owned(),
        // Nothing raised is the good case.
        "try:\n    save(good)\nexcept ValueError:\n    assert False, 'raised'".to_owned(),
        "try:\n    save(good)\nexcept ValueError as e:\n    pytest.fail(str(e))".to_owned(),
        "try:\n    save(good)\nexcept ValueError as e:\n    assert 'read-only' not in str(e)".to_owned(),
        "try:\n    save(good)\nexcept ValueError as e:\n    assert e.code != 4".to_owned(),
        "try:\n    save(good)\nexcept ValueError as e:\n    assert not e.fatal".to_owned(),
        "try:\n    save(good)\nexcept ValueError as e:\n    self.assertNotIn('read-only', str(e))".to_owned(),
    ] {
        assert_eq!(py(&body), NOTHING, "{body}");
    }
}
