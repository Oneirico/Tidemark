//! Tests that cannot fail though they assert: caught and replaced (#168).
use serde_json::json;

use super::*;
use crate::checks::test_count::harness::{findings, keys};

fn python(text: &str) -> Vec<String> {
    keys(&findings(&TestAssertions, json!({}), &[("test_a.py", text)]))
}

/// A test whose `try` holds an assertion, with `clauses` after the block.
fn tried(clauses: &str) -> String {
    format!("def test_a():\n    try:\n        r = run()\n        assert r == 1\n{clauses}")
}

const NOTHING: [&str; 0] = [];
const CAUGHT: [&str; 1] = ["test_a.py:caught:test_a"];

#[test]
fn a_test_whose_every_assertion_is_swallowed_is_caught() {
    for clauses in [
        "    except Exception: pass\n",
        "    except AssertionError:\n        pass\n",
        "    except:\n        print('failed')\n",
        "    except (ValueError, AssertionError) as e:\n        print(e)\n",
        "    except BaseException as e:\n        log.error(e)\n",
        // A failure shown as a skip never turns the run red.
        "    except Exception as e:\n        pytest.skip(f'no server: {e}')\n",
        // The first clause passes on another error; the assertion's failure is swallowed.
        "    except ImportError:\n        raise\n    except Exception:\n        pass\n",
        "    except Exception:\n        assert True\n",
        "    except Exception:\n        pass\n    finally:\n        close()\n",
    ] {
        assert_eq!(python(&tried(clauses)), CAUGHT, "{clauses}");
    }
    let method = "class TestA(TestCase):\n    def test_a(self):\n        for x in xs:\n            try:\n                self.assertEqual(f(x), 1)\n            except Exception:\n                continue\n";
    let found = findings(&TestAssertions, json!({}), &[("test_a.py", method)]);
    assert_eq!(keys(&found), CAUGHT);
    assert_eq!(found.first().map(|f| (f.severity, f.line)), Some((Severity::Medium, 2)));
}

#[test]
fn a_test_that_an_assertion_can_still_fail_is_not_caught() {
    for clauses in [
        // Not what an assertion throws.
        "    except ValueError:\n        pass\n",
        "    except (KeyError, errors.Timeout) as e:\n        print(e)\n",
        // The handler fails the test.
        "    except Exception:\n        raise\n",
        "    except Exception as e:\n        raise RuntimeError('run') from e\n",
        "    except AssertionError:\n        raise\n    except Exception:\n        pass\n",
        "    except Exception as e:\n        pytest.fail(str(e))\n",
        "    except Exception as e:\n        self.fail(str(e))\n",
        "    except Exception as e:\n        assert 'refused' in str(e)\n",
        "    except Exception:\n        sys.exit(1)\n",
        // An assertion outside the block.
        "    except Exception:\n        pass\n    assert done()\n",
        "    except Exception:\n        pass\n    else:\n        assert done()\n",
        "    except Exception:\n        pass\n    finally:\n        assert closed()\n",
        // The failure is recorded, and asserted on or raised after.
        "    except AssertionError as e:\n        errors.append(e)\n    assert not errors\n",
        "    except Exception as e:\n        _fail(e)\n",
        "    except Exception as e:\n        helpers.fail_with(e)\n",
        "    except AssertionError as e:\n        errors.append(e)\n    if errors:\n        raise errors[0]\n",
    ] {
        assert_eq!(python(&tried(clauses)), NOTHING, "{clauses}");
    }
}

#[test]
fn a_handler_that_only_counts_or_logs_failures_is_caught() {
    for said in ["failures.append(e)", "failed(e)", "log_failure(e)", "on_fail = e"] {
        assert_eq!(python(&tried(&format!("    except Exception as e:\n        {said}\n"))), CAUGHT, "{said}");
    }
}

#[test]
fn a_test_whose_answer_the_file_reads_is_not_caught() {
    let script = "def test_a():\n    try:\n        assert run() == 1\n        return True\n    except Exception as e:\n        print(e)\n        return False\n\n";
    for runner in [
        "results.append(test_a())\n",
        "ok = test_a() and test_b()\n",
        "for run in [test_a, test_b]:\n    run()\n",
        "sys.exit(0 if asyncio.run(test_a()) else 1)\n",
    ] {
        assert_eq!(python(&format!("{script}{runner}")), NOTHING, "{runner}");
    }
    // pytest drops what a test returns, and so does a bare call.
    for runner in ["", "test_a()\n", "asyncio.run(test_a())\n"] {
        assert_eq!(python(&format!("{script}{runner}")), CAUGHT, "{runner}");
    }
    let silent = script.replace("return True", "pass").replace("return False", "return");
    assert_eq!(python(&format!("{silent}results.append(test_a())\n")), CAUGHT);
}

#[test]
fn what_pytest_throws_is_no_exception_and_a_nested_function_runs_elsewhere() {
    // `pytest.raises` and `pytest.fail` throw a `BaseException`.
    let raises = "def test_a():\n    try:\n        with pytest.raises(ValueError):\n            run()\n    except Exception:\n        pass\n";
    assert_eq!(python(raises), NOTHING);
    assert_eq!(python(&raises.replace("except Exception", "except BaseException")), CAUGHT);
    let nested = "def test_a():\n    try:\n        def seen(x):\n            assert x == 1\n        run(seen)\n    except Exception:\n        pass\n";
    assert_eq!(python(nested), NOTHING);
}

#[test]
fn a_test_a_later_function_of_its_name_replaces_never_runs() {
    let two = "def test_a():\n    assert f() == 1\n\ndef test_b():\n    assert f() == 2\n\ndef test_a():\n    assert f() == 3\n";
    let found = findings(&TestAssertions, json!({}), &[("test_a.py", two)]);
    assert_eq!(keys(&found), ["test_a.py:replaced:test_a"]);
    assert_eq!(found.first().map(|f| (f.severity, f.line)), Some((Severity::Medium, 1)));
    let methods = "class TestA:\n    @pytest.mark.parametrize('x', [1])\n    @patch('app.db')\n    def test_a(self, db, x):\n        assert f(x) == 1\n\n    async def test_a(self):\n        assert f() == 3\n";
    assert_eq!(python(methods), ["test_a.py:replaced:test_a"]);
}

#[test]
fn functions_of_one_name_that_all_run_or_never_meet_are_not_replaced() {
    let twice = |decorator: &str| {
        format!("{decorator}\ndef test_a():\n    assert f() == 1\n\n{decorator}\ndef test_a():\n    assert f() == 2\n")
    };
    for decorator in ["@test()", "@overload", "@app.tool", "@suite.case('a')"] {
        assert_eq!(python(&twice(decorator)), NOTHING, "{decorator}");
    }
    for text in [
        "class TestA:\n    def test_a(self):\n        assert f() == 1\n\nclass TestB:\n    def test_a(self):\n        assert f() == 2\n",
        "if FAST:\n    def test_a():\n        assert f() == 1\nelse:\n    def test_a():\n        assert f() == 2\n",
        "try:\n    import x\n    def test_a():\n        assert f() == 1\nexcept ImportError:\n    def test_a():\n        assert f() == 2\n",
        "def test_a():\n    assert f() == 1\n\nif SLOW:\n    def test_a():\n        assert f() == 2\n",
        "def test_a():\n    assert f() == 1\n\nclass TestA:\n    def test_a(self):\n        assert f() == 2\n",
        "class A:\n    @property\n    def test_a(self):\n        assert self.x\n        return self.x\n\n    @test_a.setter\n    def test_a(self, x):\n        assert x\n",
        "def test_a():\n    assert f() == 1\n\nsuite.append(test_a)\n\ndef test_a():\n    assert f() == 2\n",
    ] {
        assert_eq!(python(text), NOTHING, "{text}");
    }
}

#[test]
fn a_test_is_reported_once_under_the_kind_it_already_had() {
    let none = "def test_a():\n    f()\n\ndef test_a():\n    assert f() == 1\n";
    assert_eq!(python(none), ["test_a.py:none:test_a"]);
    let trivial = "def test_a():\n    try:\n        f()\n        assert True\n    except Exception:\n        pass\n";
    assert_eq!(python(trivial), ["test_a.py:trivial:test_a"]);
    let both = format!("{}\ndef test_a():\n    assert f() == 1\n", tried("    except Exception:\n        pass\n"));
    assert_eq!(python(&both), ["test_a.py:replaced:test_a"]);
}

/// A look at the whole file from each test took minutes here (#186); one pass
/// takes a second or two, so the limit holds on a busy machine too.
#[test]
fn thousands_of_tests_in_a_file_are_read_in_one_pass() {
    let python: String = (0..10_000).map(|i| format!("def test_{i}():\n    assert f({i}) == {i}\n\n")).collect();
    let script: String = (0..10_000).map(|i| format!("it('{i}', () => {{ expect(f({i})).toBe({i}); }});\n")).collect();
    let script = format!("import {{ expect, it }} from 'vitest';\n{script}");
    let start = std::time::Instant::now();
    let last = "def test_0():\n    assert g() == 1\n";
    let found = findings(&TestAssertions, json!({}), &[("test_a.py", &(python + last)), ("a.test.ts", &script)]);
    assert_eq!(keys(&found), ["test_a.py:replaced:test_0"]);
    assert!(start.elapsed() < std::time::Duration::from_secs(30), "{:?}", start.elapsed());
}
