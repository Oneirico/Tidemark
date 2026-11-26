use std::time::Duration;

use crate::lang::testing::tests_of;
use crate::lang::{JULIA, parse};

fn count(text: &str) -> usize {
    let parsed = parse(&JULIA, "runtests.jl", text, Duration::from_secs(5));
    assert!(parsed.issues.is_empty(), "{:?}", parsed.issues);
    let tree = parsed.tree.unwrap();
    let found = tests_of(&JULIA, &tree, text);
    assert!(found.iter().all(|t| t.body.is_none() && t.name.is_none()));
    found.len()
}

#[test]
fn assertion_macros_are_tests_and_a_testset_is_not() {
    // The JavaScript's case (#18).
    assert_eq!(count("@testset \"g\" begin\n  @test 1 == 1\n  @test_throws ErrorException f()\nend\n"), 2);
    assert_eq!(count("@test_broken f(1) == 2\n@test_skip g()\n@test(a == b)\n"), 3);
}

#[test]
fn a_test_in_a_comment_or_string_is_not_a_test() {
    assert_eq!(count("# @test 1 == 1\ns = \"@test x\"\n#= @test y =#\n@testsuite f()\n"), 0);
}
