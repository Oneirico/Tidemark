//! The checks that read Go's `records`, `seams` and `literals` (#92): for each,
//! a planted violation and the nearest code that must pass. What each
//! capability finds is tested in the pack (`lang/go/tests_records.rs`).
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::context::{Ctx, SourceFile};
use super::finding::Scope;
use super::{Check, Output, by_id};
use crate::lang::pack_of;

fn file(rel: &str, text: &str) -> SourceFile {
    let is_test = rel.ends_with("_test.go");
    SourceFile::new(PathBuf::from(rel), rel.to_owned(), pack_of(rel).unwrap(), is_test, Scope::Runtime, text.to_owned())
}

/// `rule@file:line` for each finding of check `id`.
fn run(id: &str, settings: Value, files: &[(&str, &str)]) -> Vec<String> {
    let check: &dyn Check = by_id(id).unwrap();
    let files: Vec<SourceFile> = files.iter().map(|(rel, text)| file(rel, text)).collect();
    let ctx = Ctx::new(Path::new("."), &files);
    let Value::Object(settings) = settings else { panic!("settings must be an object") };
    assert_eq!(check.validate(&settings), Ok(()), "{id}");
    let mut out: Vec<String> = check
        .run(&ctx, &settings)
        .into_iter()
        .filter_map(|o| match o {
            Output::Finding(f) => Some(format!("{}@{}:{}", f.rule, f.file, f.line)),
            _ => None,
        })
        .collect();
    out.sort();
    out
}

const NONE: [&str; 0] = [];

// records: `shapes` pairs two structs written for one role.
#[test]
fn shapes_reports_two_go_structs_of_one_role_and_passes_one_that_embeds_the_other() {
    let user = "package a\n\ntype User struct {\n\tID, Name string\n\tEmail string\n\tAge int\n}\n";
    let account =
        "package b\n\ntype Account struct {\n\tID    string\n\tName  string\n\tEmail string\n\tAge   int\n}\n";
    let found = run("shapes", json!({}), &[("a/user.go", user), ("b/account.go", account)]);
    assert_eq!(found, ["overlap@a/user.go:3"]);
    // Embedding promotes the fields: the two share them by design.
    let admin = "package b\n\ntype Admin struct {\n\tUser\n\tID, Name string\n\tEmail string\n\tAge int\n}\n";
    assert_eq!(run("shapes", json!({}), &[("a/user.go", user), ("b/admin.go", admin)]), NONE);
}

const STORE: &str = "package store\n\ntype Store interface {\n\tGet(id string) string\n\tPut(id, v string)\n}\n";
const MEMORY: &str = "package store\n\ntype Memory struct{ m map[string]string }\n\nfunc (s *Memory) Get(id string) string { return s.m[id] }\n\nfunc (s *Memory) Put(id, v string) { s.m[id] = v }\n";

// seams: `single-implementation` counts what satisfies an interface, from any file.
#[test]
fn single_implementation_reports_a_go_interface_one_type_satisfies_and_passes_one_with_a_test_double() {
    let found = run("single-implementation", json!({}), &[("store/store.go", STORE), ("store/memory.go", MEMORY)]);
    assert_eq!(found, ["one-implementation@store/store.go:3"]);
    // The double never names the interface; its methods are enough.
    let fake = "package store\n\ntype fake struct{}\n\nfunc (fake) Get(string) string { return \"\" }\nfunc (fake) Put(string, string) {}\n";
    let files = [("store/store.go", STORE), ("store/memory.go", MEMORY), ("store/store_test.go", fake)];
    assert_eq!(run("single-implementation", json!({}), &files), NONE);
}

#[test]
fn single_implementation_counts_an_asserted_go_type_once_and_a_partial_one_not_at_all() {
    let asserted = format!("{MEMORY}\nvar _ Store = (*Memory)(nil)\n");
    let partial = "package store\n\ntype Disk struct{}\n\nfunc (Disk) Get(string) string { return \"\" }\n";
    let files = [("store/store.go", STORE), ("store/memory.go", asserted.as_str()), ("store/disk.go", partial)];
    assert_eq!(run("single-implementation", json!({}), &files), ["one-implementation@store/store.go:3"]);
    // A struct that embeds one takes on its methods: a second implementation.
    let wrapped = "package store\n\ntype Logged struct{ *Memory }\n";
    let files = [("store/store.go", STORE), ("store/memory.go", MEMORY), ("store/logged.go", wrapped)];
    assert_eq!(run("single-implementation", json!({}), &files), NONE);
}

#[test]
fn single_implementation_reports_a_go_wrapper_with_one_caller_and_passes_one_that_adds_a_literal() {
    let wrapper = "package a\n\nfunc load(id string) string { return fetch(id) }\n";
    let caller = "package a\n\nfunc run() { _ = load(\"x\") }\n";
    let found = run("single-implementation", json!({}), &[("a/load.go", wrapper), ("a/run.go", caller)]);
    assert_eq!(found, ["one-caller@a/load.go:3"]);
    let names = "package a\n\nfunc load(id string) string { return fetch(\"users\", id) }\n";
    assert_eq!(run("single-implementation", json!({}), &[("a/load.go", names), ("a/run.go", caller)]), NONE);
}

// literals: one message or payload written out by hand in many files.
#[test]
fn literals_reports_a_go_message_in_three_files_and_passes_one_built_by_a_format() {
    let plain = |p: &str| format!("package {p}\n\nfunc f() error {{ return errors.New(\"the account is locked\") }}\n");
    let (a, b, c) = (plain("a"), plain("b"), plain("c"));
    let found = run("literals", json!({}), &[("a/a.go", &a), ("b/b.go", &b), ("c/c.go", &c)]);
    assert_eq!(found.len(), 3, "{found:?}");
    let formatted = |p: &str| {
        format!("package {p}\n\nfunc f(id int) error {{ return fmt.Errorf(\"the account %d is locked\", id) }}\n")
    };
    let (a, b, c) = (formatted("a"), formatted("b"), formatted("c"));
    assert_eq!(run("literals", json!({}), &[("a/a.go", &a), ("b/b.go", &b), ("c/c.go", &c)]), NONE);
}

#[test]
fn literals_reports_a_go_payload_in_three_files_and_passes_one_built_around_a_value() {
    let payload = |p: &str| format!("package {p}\n\nvar r = Refusal{{Code: 403, Errors: []string{{}}}}\n");
    let (a, b, c) = (payload("a"), payload("b"), payload("c"));
    let found = run("literals", json!({}), &[("a/a.go", &a), ("b/b.go", &b), ("c/c.go", &c)]);
    assert_eq!(found.len(), 3, "{found:?}");
    let built = |p: &str| format!("package {p}\n\nvar r = Refusal{{Code: code, Errors: []string{{}}}}\n");
    let (a, b, c) = (built("a"), built("b"), built("c"));
    assert_eq!(run("literals", json!({}), &[("a/a.go", &a), ("b/b.go", &b), ("c/c.go", &c)]), NONE);
}
