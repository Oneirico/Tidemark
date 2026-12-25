//! `always-true` (#168): conditions that hold whatever the code does.
use serde_json::json;

use super::*;
use crate::checks::test_count::harness::{findings, keys};

/// What an assertion of `condition` is reported as, in a file that starts with `head`.
fn with(head: &str, condition: &str) -> Vec<String> {
    let text = format!("{head}def test_a():\n    assert {condition}, 'why'\n");
    keys(&findings(&TestTautology, json!({}), &[("test_a.py", &text)]))
}

const NOTHING: [&str; 0] = [];

#[test]
fn a_condition_that_is_always_true_is_reported() {
    for condition in [
        "x == 2 or True",
        "True or x == 2",
        "a or b or 'message'",
        "len(x) >= 0",
        "0 <= len(x)",
        "x is None or len(x) >= 0",
    ] {
        let key: String = condition.split_whitespace().collect();
        assert_eq!(with("", condition), [format!("test_a.py:always-true:{key}")], "{condition}");
    }
    // The key is the condition, not the parentheses and comments around it.
    let wrapped = "(\n        # either\n        x == 2 or 1  # maybe\n    )";
    assert_eq!(with("", wrapped), ["test_a.py:always-true:x==2or1"]);
    let unittest = "class TestA(TestCase):\n    def test_a(self):\n        self.assertTrue(len(f(x)) >= 0)\n";
    let found = findings(&TestTautology, json!({}), &[("test_a.py", unittest)]);
    assert_eq!(keys(&found), ["test_a.py:always-true:len(f(x))>=0"]);
    assert_eq!(found.first().map(|f| (f.severity, f.line)), Some((Severity::Low, 3)));
}

#[test]
fn a_condition_that_can_be_false_passes() {
    for condition in [
        "len(x) > 0",
        "len(x) >= 1",
        "0 < len(x)",
        "len(x) <= 0",
        "0 <= len(x) <= 5",
        "x >= 0",
        "x or False",
        "x or 0",
        "x or ''",
        "x or None",
        "x == 2 and True",
        "isinstance(x, list) and len(x) >= 0",
        "f(x or True)",
        "(x or True) == y",
        "not (x or True)",
        "x.len(y) >= 0",
        "any(len(y) >= 0 for y in x)",
        // `test-assertions`' `trivial`, and not this too.
        "True",
    ] {
        assert_eq!(with("", condition), NOTHING, "{condition}");
    }
}

#[test]
fn a_len_that_is_not_the_builtin_may_be_negative() {
    for head in [
        "from vectors import len\n",
        "from vectors import signed as len\n",
        "def len(x):\n    return x.size\n",
        "len = signed\n",
        "def check(len):\n    pass\n",
    ] {
        assert_eq!(with(head, "len(x) >= 0"), NOTHING, "{head}");
    }
    // Reading it is not binding it.
    assert_eq!(with("n = max(xs, key=len)\nm = f(len=2)\n", "len(x) >= 0"), ["test_a.py:always-true:len(x)>=0"]);
}
