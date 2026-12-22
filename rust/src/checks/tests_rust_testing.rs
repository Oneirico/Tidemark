//! The checks that read Rust's mocks (`testing`, #133): each with a planted
//! violation and the nearest code that must pass.
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::context::{Ctx, SourceFile};
use super::finding::Scope;
use super::{Check, Output, by_id};
use crate::lang::pack_of;

fn file(rel: &str, text: &str) -> SourceFile {
    let is_test = rel.ends_with("tests.rs");
    SourceFile::new(PathBuf::from(rel), rel.to_owned(), pack_of(rel).unwrap(), is_test, Scope::Runtime, text.to_owned())
}

/// `rule@file:line:key` for each finding of check `id`.
fn run(id: &str, settings: Value, files: &[(&str, &str)]) -> Vec<String> {
    let check: &dyn Check = by_id(id).unwrap();
    let files: Vec<SourceFile> = files.iter().map(|(rel, text)| file(rel, text)).collect();
    let ctx = Ctx::new(Path::new("."), &files);
    let Value::Object(settings) = settings else { panic!("settings must be an object") };
    assert_eq!(check.validate(&settings), Ok(()), "{id}");
    check
        .run(&ctx, &settings)
        .into_iter()
        .filter_map(|o| match o {
            Output::Finding(f) => Some(format!("{}@{}:{}:{}", f.rule, f.file, f.line, f.key)),
            _ => None,
        })
        .collect()
}

const MOCKED: &str = r#"use super::*;
use mockall::predicate::eq;

#[test]
fn wiring() {
    let mut store = MockStore::new();
    store.expect_save().with(eq("a")).times(1).returning(|_| Ok(()));
    place(&store, "a");
}

#[test]
fn checked() {
    let mut store = MockStore::default();
    store.expect_save().once().returning(|_| Ok(()));
    place(&store, "a");
    store.checkpoint();
}

#[test]
fn result() {
    let mut store = MockStore::new();
    store.expect_save().times(1).returning(|_| Ok(()));
    assert_eq!(place(&store, "a"), Ok(1));
}

#[test]
fn faked() {
    let mut mailer = Mailer::faux();
    faux::when!(mailer.send).then_return(Ok(()));
    assert!(notify(&mailer).is_ok());
}
"#;

// mocks: a test whose only assertions are a mock's expectations is low; one
// that also checks what the code returned passes.
#[test]
fn test_mocks_reports_a_rust_test_that_asserts_only_on_its_mocks() {
    let found = run("test-mocks", json!({}), &[("src/orders/tests.rs", MOCKED)]);
    assert_eq!(found, ["only-mocks@src/orders/tests.rs:5:wiring", "only-mocks@src/orders/tests.rs:12:checked"]);
}

// mocks: four stand-ins for four tests, under the default; more than one a
// test is reported once. A mock's declaration, a server that serves
// requests, and a value named like a mock are not stand-ins.
#[test]
fn test_mocks_counts_rust_stand_ins_and_not_their_declarations_or_servers() {
    let tight = run("test-mocks", json!({ "maxPerTest": 1 }), &[("src/orders/tests.rs", MOCKED)]);
    assert!(!tight.iter().any(|f| f.starts_with("density@")), "{tight:?}");
    let more = MOCKED.replace(
        "let mut mailer = Mailer::faux();",
        "let mut mailer = Mailer::faux();\n    let _q = MockQueue::<u8>::new();",
    );
    let over = run("test-mocks", json!({ "maxPerTest": 1 }), &[("src/orders/tests.rs", &more)]);
    assert!(over.contains(&"density@src/orders/tests.rs:6:density".to_owned()), "{over:?}");
    let near = r#"mock! { pub Store {} impl Save for Store { fn save(&self, k: &str) -> Result<(), E>; } }

#[test]
fn a() {
    let server = MockServer::start();
    let m = Mockito::new();
    let s = mock_store();
    let c = Mocker::new();
    assert_eq!(fetch(&server.url(), &m, &s, &c), 1);
}
"#;
    assert_eq!(run("test-mocks", json!({ "maxPerTest": 1 }), &[("src/tests.rs", near)]), Vec::<String>::new());
}

// mocks: an expectation with a count fails the test when unmet, so a test
// holding one asserts; one without a count, or one met by any number of
// calls, is a stub.
#[test]
fn test_assertions_counts_a_rust_mock_expectation_with_a_count_and_not_a_stub() {
    let text = r#"#[test]
fn counted() {
    let mut store = MockStore::new();
    store.expect_save().times(1).returning(|_| Ok(()));
    place(&store, "a");
}

#[test]
fn stub_only() {
    let mut store = MockStore::new();
    store.expect_save().returning(|_| Ok(()));
    place(&store, "a");
}

#[test]
fn any_number() {
    let mut store = MockStore::new();
    store.expect_save().times(..).returning(|_| Ok(()));
    place(&store, "a");
}
"#;
    let found = run("test-assertions", json!({}), &[("src/orders/tests.rs", text)]);
    assert_eq!(
        found,
        ["none@src/orders/tests.rs:9:stub_only", "trivial@src/orders/tests.rs:16:any_number"],
        "{found:?}"
    );
}
