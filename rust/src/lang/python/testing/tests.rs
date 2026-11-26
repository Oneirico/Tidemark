use std::time::Duration;

use crate::lang::testing::tests_of;
use crate::lang::{PYTHON, parse};

fn names(text: &str) -> Vec<String> {
    let parsed = parse(&PYTHON, "test_a.py", text, Duration::from_secs(5));
    assert!(parsed.issues.is_empty(), "{:?}", parsed.issues);
    let tree = parsed.tree.unwrap();
    tests_of(&PYTHON, &tree, text).into_iter().filter_map(|t| t.name).collect()
}

#[test]
fn module_functions_named_test_are_tests_and_a_helper_is_not() {
    // The JavaScript's case (#18).
    let text = "def test_a():\n    pass\n\nasync def test_b():\n    pass\n\ndef helper():\n    pass\n";
    assert_eq!(names(text), ["test_a", "test_b"]);
}

#[test]
fn methods_of_a_class_are_tests_decorated_or_not() {
    let text = "class TestA:\n    def test_a(self):\n        pass\n\n    @pytest.mark.slow\n    def test_b(self):\n        pass\n\n    def helper(self):\n        pass\n\nclass Checks(unittest.TestCase):\n    def test_c(self):\n        pass\n";
    assert_eq!(names(text), ["test_a", "test_b", "test_c"]);
}

#[test]
fn a_nested_function_or_a_quoted_def_is_not_a_test() {
    // The JavaScript counted any `def test…` line; neither runner collects a
    // function defined inside another, so the tree does not either.
    let text = "def helper():\n    def test_inner():\n        pass\n    return test_inner\n\ns = '''\ndef test_quoted():\n    pass\n'''\n# def test_commented():\n";
    assert!(names(text).is_empty());
}
