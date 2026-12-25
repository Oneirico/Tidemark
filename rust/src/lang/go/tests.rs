//! The Go pack read against Go source: the grammar, and what each capability
//! finds and leaves alone. The checks that use them are tested through Go
//! files in `checks/tests_go.rs`.
use std::collections::HashSet;
use std::time::Duration;

use tree_sitter::{Node, Tree};

use crate::lang::functions::functions_of;
use crate::lang::modules::{Binds, imports_of, strings_of};
use crate::lang::testing::tests_of;
use crate::lang::{GO, captures, compile, pack_of, pack_of_fence, parse, text_of};

fn tree(text: &str) -> Tree {
    let parsed = parse(&GO, "a.go", text, Duration::from_secs(5));
    assert!(parsed.issues.is_empty(), "{:?}\n{text}", parsed.issues);
    parsed.tree.unwrap()
}

fn nodes<'t>(tree: &'t Tree, text: &str, query: &'static str, name: &str) -> Vec<Node<'t>> {
    let mut seen = HashSet::new();
    let found = captures(&GO, "a.go", tree, text, query);
    found.iter().flat_map(|c| c.all(name)).filter(|n| seen.insert(n.id())).collect()
}

fn texts(tree: &Tree, text: &str, query: &'static str, name: &str) -> Vec<String> {
    nodes(tree, text, query, name).iter().map(|n| text_of(n, text).to_owned()).collect()
}

#[test]
fn the_grammar_loads_on_this_runtime_and_owns_go_files_and_fences() {
    let language = super::grammar(".go").unwrap();
    assert!(tree_sitter::Parser::new().set_language(&language).is_ok(), "ABI {}", language.abi_version());
    assert_eq!(pack_of("cmd/app/main.go").map(|p| p.id), Some("go"));
    assert_eq!(pack_of_fence("go").map(|p| p.id), Some("go"));
    assert_eq!(pack_of_fence("golang").map(|p| p.id), Some("go"));
    assert!(pack_of("main.gox").is_none_or(|p| p.id != "go"));
}

// Go 1.26: `new` takes a value too. The released grammar takes only a type
// (vendor/tree-sitter-go/TIDEMARK.md); what it read as a type still is one.
#[test]
fn new_takes_a_value_or_a_type() {
    let argument = |text: &str| {
        let text = format!("package a\n\nvar a = {text}\n");
        let tree = tree(&text);
        let found = nodes(&tree, &text, "(argument_list . (_) @a)", "a");
        found.first().map(|n| n.kind().to_owned())
    };
    for (text, kind) in [
        ("new(2)", "int_literal"),
        ("new(\"a\")", "interpreted_string_literal"),
        ("new(x + 1)", "binary_expression"),
        ("new(f(\"a\"))", "call_expression"),
        ("new(2,)", "int_literal"),
        ("new([]int{1})", "composite_literal"),
        ("new(T)", "type_identifier"),
        ("new(*T)", "pointer_type"),
        ("new(pkg.T)", "qualified_type"),
        ("new([]int)", "slice_type"),
        ("new(map[string]int)", "map_type"),
        ("new(chan int)", "channel_type"),
        ("make([]int, 2)", "slice_type"),
    ] {
        assert_eq!(argument(text).as_deref(), Some(kind), "{text}");
    }
}

// The nearest true positives, each an error to gofmt.
#[test]
fn a_broken_new_is_still_an_error() {
    for broken in ["new(", "new(2", "new(2 3)", "new(, 2)", "new(x +)", "new(2,,)", "new(chan)", "new(map[string)"] {
        let text = format!("package a\n\nvar a = {broken}\n");
        assert!(!parse(&GO, "a.go", &text, Duration::from_secs(5)).issues.is_empty(), "{broken}");
    }
}

#[test]
fn a_broken_file_reports_an_error() {
    let parsed = parse(&GO, "a.go", "package a\n\nfunc f( {\n", Duration::from_secs(5));
    assert!(!parsed.issues.is_empty());
    assert_eq!(parse(&GO, "a.go", "package a\n\nfunc f() {}\n", Duration::from_secs(5)).issues, []);
}

#[test]
fn every_query_compiles_on_the_go_grammar() {
    let h = GO.caps.health.unwrap();
    let m = GO.caps.modules.unwrap();
    let t = GO.caps.text.unwrap();
    let s = GO.caps.testing.unwrap();
    let a = s.asserts.unwrap();
    let mut queries =
        vec![h.decisions, h.booleans, h.conditions, h.blocks, h.stubs.not_implemented, m.query, m.strings];
    queries.extend([t.comments, t.env_reads.unwrap(), t.env_defaults.unwrap()]);
    queries.extend([a.query, s.equality, s.golden.missing, s.golden.write, s.sleeps, s.snapshots, s.runs.unwrap()]);
    for q in queries {
        assert_eq!(compile(&GO, "a.go", q), Ok(()), "{q}");
    }
}

const FUNCTIONS: &str = r#"package store

func Load(path string, a, b int, rest ...string) error { return nil }

func (s *Store[K]) Get(key K) (V, bool) {
	each := func(x int) { _ = x }
	each(1)
	return zero, false
}

func (Store) String() string { return "" }

func unnamed(int, string) {}

func asm(x int) int
"#;

#[test]
fn functions_and_methods_are_named_and_their_parameters_counted_as_passed() {
    let t = tree(FUNCTIONS);
    let found: Vec<(String, usize)> =
        functions_of(&GO, &t, FUNCTIONS).into_iter().map(|f| (f.name, f.params)).collect();
    let want = [("Load", 4), ("Store.Get", 1), ("<anonymous>", 1), ("Store.String", 0), ("unnamed", 2)];
    assert_eq!(found, want.map(|(n, p)| (n.to_owned(), p)));
}

const TANGLED: &str = r#"package a

func f(xs []int, ok bool) int {
	n := 0
	for _, x := range xs {
		if x > 0 && ok || x < -9 {
			n++
		} else if x == 0 {
			continue
		} else {
			n--
		}
	}
	switch n {
	case 1, 2:
		n = 3
	case 4:
	default:
	}
	for n < 10 {
		n++
	}
	for {
		break
	}
	return n
}
"#;

#[test]
fn every_branch_loop_case_and_operator_is_a_decision_and_else_if_does_not_nest() {
    let t = tree(TANGLED);
    let h = GO.caps.health.unwrap();
    // for-range, if, &&, ||, else-if, 2 cases (not default), for-cond, for.
    assert_eq!(nodes(&t, TANGLED, h.decisions, "decision").len(), 9);
    assert_eq!(texts(&t, TANGLED, h.conditions, "condition"), ["x > 0 && ok || x < -9", "x == 0", "n < 10"]);
    assert_eq!(nodes(&t, TANGLED, h.booleans, "operator").len(), 2);
    let chained = nodes(&t, TANGLED, h.blocks, "chained");
    assert_eq!(chained.iter().map(|n| n.start_position().row + 1).collect::<Vec<_>>(), [8]);
}

#[test]
fn a_panic_that_says_not_implemented_is_a_stub_and_another_panic_is_not() {
    let text = "package a\n\nfunc f() { panic(\"not implemented\") }\nfunc g() { panic(`TODO: later`) }\nfunc h() { panic(\"unreachable\") }\nfunc i() { log(\"not implemented\") }\n";
    let t = tree(text);
    let stubs = nodes(&t, text, GO.caps.health.unwrap().stubs.not_implemented, "stub");
    assert_eq!(stubs.iter().map(|n| n.start_position().row + 1).collect::<Vec<_>>(), [3, 4]);
}

#[test]
fn every_import_spec_is_an_import_as_written() {
    let text = "package a\n\nimport \"fmt\"\n\nimport (\n\tdb \"example.com/app/internal/db\"\n\t_ \"embed\"\n\t. \"strings\"\n\t`raw/path`\n)\n\nvar s = \"import \\\"os\\\"\"\n";
    let t = tree(text);
    let imports = imports_of(&GO, "a.go", &t, text);
    let found: Vec<(&str, usize)> = imports.iter().map(|i| (i.target.as_str(), i.line)).collect();
    assert_eq!(found, [("fmt", 2), ("example.com/app/internal/db", 5), ("embed", 6), ("strings", 7), ("raw/path", 8)]);
    assert!(imports.iter().all(|i| i.binds == Binds::Load));
    // The string's contents are blanked with the comments: `os` there is no call.
    assert!(strings_of(&GO, "a.go", &t, text).iter().any(|s| text[s.start_byte..s.end_byte].contains("os")));
    assert_eq!((GO.caps.modules.unwrap().relative)("./util", "cmd/a/main.go").as_deref(), Some("cmd/a/util"));
    assert_eq!((GO.caps.modules.unwrap().relative)("example.com/x", "cmd/a/main.go"), None);
}

const TESTS: &str = r#"package a

import "testing"

func TestLoad(t *testing.T) { t.Fatal("x") }

func Test(t *testing.T) {}

func Test_snake(t *testing.T) {}

func FuzzParse(f *testing.F) {}

func TestTable(t *testing.T) {
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {})
	}
}

func Testify() {}

func TestMain(m *testing.M) {}

func Testdata(t *testing.T) {}

func BenchmarkLoad(b *testing.B) {}

func ExampleLoad() {}

func (s *Suite) TestMethod(t *testing.T) {}

func TestHelper(t *testing.T, n int) {}
"#;

#[test]
fn a_test_is_what_go_test_runs_and_a_helper_named_like_one_is_not() {
    let t = tree(TESTS);
    let found: Vec<(String, bool)> = tests_of(&GO, &t, TESTS).into_iter().map(|t| (t.name.unwrap(), t.table)).collect();
    let want = [("TestLoad", false), ("Test", false), ("Test_snake", false), ("FuzzParse", false), ("TestTable", true)];
    assert_eq!(found, want.map(|(n, b)| (n.to_owned(), b)));
}

#[test]
fn a_subtest_outside_a_loop_does_not_make_a_test_table_driven() {
    let text = "package a\n\nimport \"testing\"\n\nfunc TestOne(t *testing.T) {\n\tt.Run(\"a\", func(t *testing.T) {})\n\tfor i := 0; i < 3; i++ {\n\t\tt.Run(\"b\", nil)\n\t}\n}\n";
    let t = tree(text);
    assert!(tests_of(&GO, &t, text).iter().all(|t| !t.table));
}
