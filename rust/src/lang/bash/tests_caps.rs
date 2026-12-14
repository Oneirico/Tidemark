//! What the shell pack's capabilities find: functions, and bats tests.
use std::time::Duration;

use crate::lang::functions::functions_of;
use crate::lang::testing::tests_of;
use crate::lang::{BASH, parse};

const BUDGET: Duration = Duration::from_secs(5);

/// Each function's name and first and last lines (1-based), and the parse's issues.
fn functions(path: &str, text: &str) -> (Vec<(String, usize, usize)>, usize) {
    let parsed = parse(&BASH, path, text, BUDGET);
    let tree = parsed.tree.unwrap();
    let found = functions_of(&BASH, &tree, text)
        .into_iter()
        .map(|f| (f.name, f.span.start_line + 1, f.span.end_line + 1))
        .collect();
    (found, parsed.issues.len())
}

fn named(found: &[(String, usize, usize)]) -> Vec<&str> {
    found.iter().map(|(n, ..)| n.as_str()).collect()
}

#[test]
fn both_forms_of_a_function_are_functions_with_their_bodies() {
    let text = "f() {\n  echo a\n}\nfunction g {\n  echo b\n}\nfunction h() ( echo c )\n";
    let (found, issues) = functions("a.sh", text);
    assert_eq!(issues, 0);
    assert_eq!(found, [("f".to_owned(), 1, 3), ("g".to_owned(), 4, 6), ("h".to_owned(), 7, 7)]);
    let parsed = parse(&BASH, "a.sh", text, BUDGET);
    let f = functions_of(&BASH, parsed.tree.as_ref().unwrap(), text).remove(0);
    assert_eq!(&text[f.body.start_byte..f.body.end_byte], "{\n  echo a\n}");
    assert_eq!(f.params, 0);
}

// The nearest false positive: a function written into a heredoc is text.
#[test]
fn a_function_inside_a_heredoc_is_not_a_function() {
    let text = "cat >run.sh <<'EOF'\nk() {\n  echo x\n}\nEOF\ncat <<EOF\nm() { echo \"$y\"; }\nEOF\n";
    let (found, issues) = functions("a.sh", text);
    assert_eq!(issues, 0);
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn a_bats_test_is_a_function_named_by_its_test_and_keeps_every_position() {
    let text = "setup() {\n  load helper\n}\n\n@test \"adds two\" {\n  run add 1 2\n}\n\t@test 'é one' {\n  :\n}\n";
    let (found, issues) = functions("t/add.bats", text);
    assert_eq!(issues, 0);
    assert_eq!(
        found,
        [("setup".to_owned(), 1, 3), ("@test adds two".to_owned(), 5, 7), ("@test é one".to_owned(), 8, 10)]
    );
    let prepared = super::bats::prepare("t/add.bats", text).unwrap();
    assert_eq!(prepared.len(), text.len());
    assert_eq!(prepared.lines().nth(4), Some("@test()          {"));
}

// Not bats: the same line in a shell script, or not a header bats would take.
#[test]
fn only_a_bats_header_in_a_bats_file_is_a_test() {
    assert_eq!(super::bats::prepare("a.sh", "@test \"x\" {\n}\n"), None);
    for line in ["@test \"x\"{\n", "@test{\n", "@test  {\n", "echo @test \"x\" {\n", "@testing \"x\" {\n"] {
        assert_eq!(super::bats::header(line), None, "{line}");
    }
    let (found, _) = functions("a.bats", "f() {\n  echo '@test \"x\" {'\n}\n");
    assert_eq!(named(&found), ["f"]);
}

#[test]
fn a_bats_file_s_tests_are_named_without_their_quotes_and_have_bodies() {
    let text = "helper() {\n  :\n}\n@test \"exits zero\" {\n  run tool\n  [ \"$status\" -eq 0 ]\n}\n@test plain words {\n  true\n}\n";
    let parsed = parse(&BASH, "t/tool.bats", text, BUDGET);
    let tree = parsed.tree.unwrap();
    let tests = tests_of(&BASH, &tree, text);
    let names: Vec<_> = tests.iter().map(|t| t.name.clone().unwrap()).collect();
    assert_eq!(names, ["exits zero", "plain words"]);
    assert!(tests.iter().all(|t| t.body.is_some_and(|b| b.kind() == "compound_statement")));
    // The same text read as a script holds no test.
    let tree = parse(&BASH, "t/tool.sh", text, BUDGET).tree.unwrap();
    assert!(tests_of(&BASH, &tree, text).is_empty());
}
