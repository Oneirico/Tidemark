//! The checks that read a language, over shell and bats (#93): for each
//! capability the shell pack sets, the checks that use it, each with a
//! planted violation and the nearest code that must pass. What each
//! capability finds is tested in the pack (`lang/bash/`).
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::context::{Ctx, SourceFile};
use super::finding::Scope;
use super::{Check, Output, by_id};
use crate::lang::pack_of;

fn file(rel: &str, text: &str) -> SourceFile {
    let is_test = rel.ends_with(".bats");
    SourceFile::new(PathBuf::from(rel), rel.to_owned(), pack_of(rel).unwrap(), is_test, Scope::Runtime, text.to_owned())
}

fn outputs(id: &str, settings: Value, files: &[(&str, &str)]) -> Vec<Output> {
    let check: &dyn Check = by_id(id).unwrap();
    let files: Vec<SourceFile> = files.iter().map(|(rel, text)| file(rel, text)).collect();
    let ctx = Ctx::new(Path::new("."), &files);
    let Value::Object(settings) = settings else { panic!("settings must be an object") };
    assert_eq!(check.validate(&settings), Ok(()), "{id}");
    check.run(&ctx, &settings)
}

/// `rule@file:line` for each finding of check `id`.
fn run(id: &str, settings: Value, files: &[(&str, &str)]) -> Vec<String> {
    outputs(id, settings, files)
        .into_iter()
        .filter_map(|o| match o {
            Output::Finding(f) => Some(format!("{}@{}:{}", f.rule, f.file, f.line)),
            _ => None,
        })
        .collect()
}

fn one(id: &str, text: &str) -> Vec<String> {
    run(id, json!({}), &[("deploy/a.sh", text)])
}

/// A function of `n` commands, one per line.
fn long(name: &str, n: usize) -> String {
    format!("{name}() {{\n{}}}\n", "  step\n".repeat(n))
}

// functions: `size` measures a shell function; a heredoc's is text.
#[test]
fn size_reports_a_100_line_shell_function_and_passes_one_in_a_heredoc() {
    let text = format!("#!/bin/sh\n{}\n{}", long("ok", 10), long("release", 100));
    assert_eq!(one("size", &text), ["function@deploy/a.sh:15"]);
    let heredoc = format!("cat >gen.sh <<'EOF'\n{}EOF\n", long("release", 100));
    assert_eq!(one("size", &heredoc), Vec::<String>::new());
}

// health: `complexity` counts a shell function's branches, arms and `&&`s.
#[test]
fn complexity_reports_a_tangled_shell_function_and_passes_a_flat_one() {
    let tangled = "f() {\n  if [ -n \"$a\" ] && [ -n \"$b\" ] && [ -n \"$c\" ] && [ -n \"$d\" ]; then\n    for x in $a; do\n      case $x in\n        y)\n          while true; do\n            if [ -f z ]; then\n              echo deep\n            fi\n          done\n          ;;\n      esac\n    done\n  fi\n}\n";
    let found = one("complexity", tangled);
    for rule in ["conditional", "nesting"] {
        assert!(found.iter().any(|f| f.starts_with(rule)), "{rule}: {found:?}");
    }
    let flat = "f() {\n  if [ -n \"$a\" ] && [ -n \"$b\" ]; then\n    echo 1\n  elif [ -n \"$c\" ]; then\n    echo 2\n  fi\n  [ -f x ] || exit 1\n}\n";
    assert_eq!(one("complexity", flat), Vec::<String>::new());
}

// health: `stubs` reads "not implemented" said by a shell function.
#[test]
fn stubs_reports_a_not_implemented_shell_function_and_passes_a_no_op_hook() {
    let stub = "rollback() {\n  echo \"not implemented\" >&2\n  exit 1\n}\n";
    assert_eq!(one("stubs", stub).len(), 1, "{:?}", one("stubs", stub));
    let hook = "rollback() {\n  :\n}\nusage() {\n  echo \"implemented commands: up, down\"\n}\n";
    assert_eq!(one("stubs", hook), Vec::<String>::new());
}

// functions: `duplication` finds a shell function copied into another file.
#[test]
fn duplication_reports_a_copied_shell_function_and_passes_a_different_one() {
    let body: String = (0..30).map(|i| format!("  cp \"$src/f{i}\" \"$dst/f{i}\"\n")).collect();
    let copy = format!("publish() {{\n{body}}}\n");
    let found = run("duplication", json!({}), &[("deploy/a.sh", &copy), ("deploy/b.sh", &copy)]);
    assert!(!found.is_empty(), "{found:?}");
    let other: String = (0..30).map(|i| format!("  rm -rf \"$tmp/g{i}\" || echo {i}\n")).collect();
    let other = format!("clean() {{\n{other}}}\n");
    assert_eq!(run("duplication", json!({}), &[("deploy/a.sh", &copy), ("deploy/b.sh", &other)]), Vec::<String>::new());
}

const BATS: &str = r#"setup() {
  load test_helper
}

@test "exits zero" {
  run deploy --dry-run
  [ "$status" -eq 0 ]
}

@test "prints the plan" {
  run deploy --plan
  [[ "$output" == *"3 steps"* ]]
}

@test "runs" {
  run deploy
}

@test "waits for the lock" {
  sleep 2
  assert_success
}

@test "checks with a helper" {
  run deploy
  assert_output --partial done
}
"#;

// testing: `test-count` floors a bats file's tests; `setup` is not one.
#[test]
fn test_count_floors_the_bats_tests_and_not_the_scripts() {
    let floors: Vec<(String, u64)> =
        outputs("test-count", json!({}), &[("t/deploy.bats", BATS), ("deploy/a.sh", BATS)])
            .into_iter()
            .filter_map(|o| match o {
                Output::Floor { file, value, .. } => Some((file, value)),
                _ => None,
            })
            .collect();
    assert_eq!(floors, [("t/deploy.bats".to_owned(), 5)]);
}

// testing: a bats test that runs and checks nothing asserts nothing; `run`
// then a test of `$output` (the nearest false positive) asserts.
#[test]
fn test_assertions_reports_a_bats_test_that_asserts_nothing_and_passes_one_on_its_output() {
    let found = run("test-assertions", json!({}), &[("t/deploy.bats", BATS)]);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].ends_with(":15"), "{found:?}");
}

// testing: `test-sleeps` finds a bats test's `sleep`, not a zero one.
#[test]
fn test_sleeps_reports_a_bats_sleep_and_passes_a_zero_one() {
    assert_eq!(run("test-sleeps", json!({}), &[("t/deploy.bats", BATS)]).len(), 1);
    let yields = "@test \"yields\" {\n  sleep 0\n  assert_success\n}\n";
    assert_eq!(run("test-sleeps", json!({}), &[("t/a.bats", yields)]), Vec::<String>::new());
}

// testing: `test-tautology` finds a value tested against itself.
#[test]
fn test_tautology_reports_a_bats_self_equality_and_passes_output_against_a_value() {
    let same = "@test \"same\" {\n  run deploy\n  [ \"$output\" = \"$output\" ]\n}\n";
    assert_eq!(run("test-tautology", json!({}), &[("t/a.bats", same)]), ["self-equal@t/a.bats:3"]);
    let fine = "@test \"fine\" {\n  run deploy\n  [ \"$output\" = \"done\" ]\n  assert_equal \"$output\" done\n}\n";
    assert_eq!(run("test-tautology", json!({}), &[("t/a.bats", fine)]), Vec::<String>::new());
}
