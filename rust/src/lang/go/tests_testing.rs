//! The Go pack's mocks and golden files (`testing`), read against Go source.
//! The checks that use them are tested in `checks/tests_go_testing.rs`.
use std::time::Duration;

use regex::Regex;
use tree_sitter::Tree;

use crate::lang::testing::{Mocks, guarded_write};
use crate::lang::{GO, captures, compile, parse, text_of};

fn tree(text: &str) -> Tree {
    let parsed = parse(&GO, "a_test.go", text, Duration::from_secs(5));
    assert!(parsed.issues.is_empty(), "{:?}\n{text}", parsed.issues);
    parsed.tree.unwrap()
}

fn mocks() -> &'static Mocks {
    GO.caps.testing.unwrap().mocks.unwrap()
}

#[test]
fn the_mock_and_golden_queries_compile() {
    let s = GO.caps.testing.unwrap();
    for q in [s.golden.missing, s.golden.write, mocks().calls, mocks().bindings] {
        assert_eq!(compile(&GO, "a.go", q), Ok(()), "{q}");
    }
}

/// Each callee `calls` captures that `callee` says mocks, whitespace removed.
fn mocked(text: &str) -> Vec<String> {
    let t = tree(text);
    let callee = Regex::new(mocks().callee).unwrap();
    let mut out: Vec<String> = captures(&GO, "a_test.go", &t, text, mocks().calls)
        .iter()
        .filter_map(|m| m.get("callee"))
        .map(|n| text_of(&n, text).split_whitespace().collect::<String>())
        .filter(|c| callee.is_match(c))
        .collect();
    out.dedup();
    out
}

#[test]
fn gomock_and_testify_stand_ins_are_mocks_and_a_controller_or_a_plain_value_is_not() {
    let text = r#"package a

func TestPlace(t *testing.T) {
	ctrl := gomock.NewController(t)
	store := NewMockStore(ctrl)
	gen := mocks.NewClock(t)
	m := &MockMailer{}
	n := new(mockQueue)
	o := &mocks.Bus{}
	srv := mockServer()
	buf := new(bytes.Buffer)
	s := &Store{Name: "x"}
	_ = []MockMailer{}
}
"#;
    let want = ["NewMockStore", "mocks.NewClock", "MockMailer{}", "new(mockQueue)", "mocks.Bus{}"];
    assert_eq!(mocked(text), want);
}

#[test]
fn an_expectation_or_a_record_of_calls_is_about_a_mock_and_a_result_is_not() {
    let on = Regex::new(mocks().on_mock).unwrap();
    for said in [
        "store.EXPECT().Get(\"k\").Return(v, nil)",
        "m.AssertExpectations(t)",
        "m.AssertCalled(t, \"Send\", \"a@b\")",
        "m.AssertNumberOfCalls(t, \"Send\", 1)",
        "mock.AssertExpectationsForObjects(t, a, b)",
        "assert.Len(t, m.Calls, 1)",
    ] {
        assert!(on.is_match(said), "{said}");
    }
    for said in ["assert.Equal(t, want, got)", "require.NoError(t, err)", "t.Fatalf(\"got %v\", calls)"] {
        assert!(!on.is_match(said), "{said}");
    }
}

#[test]
fn a_mock_expectation_asserts_and_one_any_number_of_times_cannot_fail() {
    let a = GO.caps.testing.unwrap().asserts.unwrap();
    let (callee, trivial) = (Regex::new(a.callee).unwrap(), Regex::new(a.trivial).unwrap());
    for c in [
        "store.EXPECT().Get(\"k\").Return",
        "m.AssertExpectations",
        "s.m.AssertCalled",
        "mock.AssertExpectationsForObjects",
    ] {
        assert!(callee.is_match(c), "{c}");
    }
    // `On` stubs a call; it fails nothing until `AssertExpectations`.
    for c in ["m.On", "m.On(\"Get\",\"k\").Return", "store.EXPECT"] {
        assert!(!callee.is_match(c), "{c}");
    }
    assert!(trivial.is_match("store.EXPECT().Get(gomock.Any()).Return(v).AnyTimes()"));
    assert!(!trivial.is_match("store.EXPECT().Get(gomock.Any()).Return(v).Times(1)"));
}

#[test]
fn nothing_restores_a_go_mock() {
    let restores = Regex::new(mocks().restores).unwrap();
    assert!(["ctrl.Finish", "m.AssertExpectations", "t.Cleanup"].iter().all(|c| !restores.is_match(c)));
}

/// The paths of the golden files a test writes when it finds them missing.
fn self_written(text: &str) -> Vec<String> {
    let t = tree(text);
    let g = &GO.caps.testing.unwrap().golden;
    let writes: Vec<_> = captures(&GO, "a_test.go", &t, text, g.write).iter().filter_map(|m| m.get("write")).collect();
    captures(&GO, "a_test.go", &t, text, g.missing)
        .iter()
        .filter_map(|m| m.get("path"))
        .filter(|p| writes.iter().any(|w| guarded_write(p, w)))
        .map(|p| text_of(&p, text).to_owned())
        .collect()
}

#[test]
fn a_golden_written_when_stat_or_read_finds_it_missing_is_self_written() {
    let text = r#"package a

func TestA(t *testing.T) {
	if _, err := os.Stat(a); os.IsNotExist(err) {
		os.WriteFile(a, got, 0o644)
	}
	if _, err := os.Stat(b); errors.Is(err, fs.ErrNotExist) {
		f, _ := os.Create(b)
		f.Write(got)
	}
	if _, err := os.ReadFile(c); err != nil {
		ioutil.WriteFile(c, got, 0644)
	}
	if _, err := os.Lstat(d); os.IsNotExist(err) {
		os.OpenFile(d, os.O_WRONLY|os.O_CREATE, 0o644)
	}
}
"#;
    assert_eq!(self_written(text), ["a", "b", "c", "d"]);
}

#[test]
fn an_update_flag_an_existing_file_or_a_write_in_the_else_is_not_self_written() {
    let text = r#"package a

func TestA(t *testing.T) {
	if *update {
		os.WriteFile(golden, got, 0o644)
	}
	if _, err := os.Stat(a); err == nil {
		os.WriteFile(a, got, 0o644)
	}
	if _, err := os.Stat(b); os.IsNotExist(err) {
		t.Fatalf("missing %s", b)
	} else {
		os.WriteFile(b, got, 0o644)
	}
	if _, err := os.Stat(c); os.IsNotExist(err) {
		os.OpenFile(c, os.O_RDONLY, 0)
	}
	want, err := os.ReadFile(d)
	if err != nil {
		t.Fatal(err)
	}
}
"#;
    assert_eq!(self_written(text), Vec::<String>::new());
}
