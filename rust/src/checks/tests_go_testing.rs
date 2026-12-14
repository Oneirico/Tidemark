//! The checks that read Go's mocks and golden files (`testing`): each with a
//! planted violation and the nearest code that must pass. What the pack finds
//! is tested in `lang/go/tests_testing.rs`.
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

const MOCKED: &str = r#"package orders

import (
	"testing"

	"github.com/stretchr/testify/assert"
	"go.uber.org/mock/gomock"
)

func TestWiring(t *testing.T) {
	ctrl := gomock.NewController(t)
	store := NewMockStore(ctrl)
	store.EXPECT().Save(gomock.Any()).Return(nil)
	Place(store, "a")
}

func TestCounted(t *testing.T) {
	m := &MockMailer{}
	m.On("Send", "a@b").Return(nil)
	Notify(m)
	m.AssertExpectations(t)
	m.AssertNumberOfCalls(t, "Send", 1)
}

func TestResult(t *testing.T) {
	ctrl := gomock.NewController(t)
	store := NewMockStore(ctrl)
	store.EXPECT().Save(gomock.Any()).Return(nil)
	assert.NoError(t, Place(store, "a"))
}

func TestStubbed(t *testing.T) {
	m := new(MockMailer)
	m.On("Send", "a@b").Return(nil)
	got := Notify(m)
	assert.Equal(t, 1, got)
}
"#;

// mocks: a test whose only assertions are a mock's expectations is low; one
// that also checks what the code returned passes.
#[test]
fn test_mocks_reports_a_go_test_that_asserts_only_on_its_mocks() {
    let found = run("test-mocks", json!({}), &[("orders/orders_test.go", MOCKED)]);
    assert_eq!(
        found,
        ["only-mocks@orders/orders_test.go:10:TestWiring", "only-mocks@orders/orders_test.go:17:TestCounted"]
    );
}

// mocks: four stand-ins for four tests, under the default; more than one a
// test is reported once. A controller and a `.On` stub are not stand-ins.
#[test]
fn test_mocks_counts_go_stand_ins_and_not_their_controllers_or_stubs() {
    let tight = run("test-mocks", json!({ "maxPerTest": 1 }), &[("orders/orders_test.go", MOCKED)]);
    assert!(!tight.iter().any(|f| f.starts_with("density@")), "{tight:?}");
    let more = MOCKED.replace("m := new(MockMailer)", "m := new(MockMailer)\n\tq := mocks.NewQueue(t)\n\t_ = q");
    let over = run("test-mocks", json!({ "maxPerTest": 1 }), &[("orders/orders_test.go", &more)]);
    assert!(over.contains(&"density@orders/orders_test.go:12:density".to_owned()), "{over:?}");
}

// mocks: an expectation fails the test when unmet, so a test holding one
// asserts; one met by any number of calls, or a bare `On` stub, does not.
#[test]
fn test_assertions_counts_a_go_mock_expectation_and_not_a_stub() {
    let text = r#"package orders

func TestExpects(t *testing.T) {
	m := &MockMailer{}
	m.On("Send", "a@b").Return(nil)
	Notify(m)
	m.AssertExpectations(t)
}

func TestStubOnly(t *testing.T) {
	m := &MockMailer{}
	m.On("Send", "a@b").Return(nil)
	Notify(m)
}

func TestAnyTimes(t *testing.T) {
	store := NewMockStore(gomock.NewController(t))
	store.EXPECT().Save(gomock.Any()).Return(nil).AnyTimes()
	Place(store, "a")
}
"#;
    let found = run("test-assertions", json!({}), &[("orders/orders_test.go", text)]);
    let names: Vec<&str> = found.iter().map(|f| f.rsplit(':').next().unwrap()).collect();
    assert_eq!(names, ["TestStubOnly", "TestAnyTimes"], "{found:?}");
}

// golden: a test that writes its golden file when it finds it missing; the
// `-update` flag a person sets is the nearest pass.
#[test]
fn test_tautology_reports_a_go_golden_written_when_missing_and_not_one_written_on_update() {
    let text = r#"package render

var update = flag.Bool("update", false, "rewrite the golden files")

func TestRender(t *testing.T) {
	got := Render()
	golden := filepath.Join("testdata", "render.golden")
	if _, err := os.Stat(golden); os.IsNotExist(err) {
		os.WriteFile(golden, got, 0o644)
	}
	want, _ := os.ReadFile(golden)
	assert.Equal(t, string(want), string(got))
}
"#;
    let found = run("test-tautology", json!({}), &[("render/render_test.go", text)]);
    assert_eq!(found, ["self-golden@render/render_test.go:8:golden"]);
    let update = text.replace("_, err := os.Stat(golden); os.IsNotExist(err)", "*update");
    assert_eq!(run("test-tautology", json!({}), &[("render/render_test.go", &update)]), Vec::<String>::new());
}
