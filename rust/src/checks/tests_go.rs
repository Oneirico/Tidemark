//! The checks that read a language, over Go (#41): for each capability the Go
//! pack sets, the checks that use it, each with a planted violation and the
//! nearest code that must pass. What each capability finds is tested in the
//! pack (`lang/go/`); these hold the pack and the checks together.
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
    run(id, json!({}), &[("pkg/a.go", text)])
}

/// A function of `n` statements, one per line.
fn long(name: &str, n: usize) -> String {
    format!("func {name}() {{\n{}}}\n", "\tx++\n".repeat(n))
}

// functions: `size` measures each function, and names a method by its type.
#[test]
fn size_reports_a_long_go_method_and_passes_one_at_the_limit() {
    let text = format!("package a\n\n{}\nfunc (s *Store) {}", long("ok", 3), &long("Load", 6)["func ".len()..]);
    assert_eq!(run("size", json!({ "maxFunctionLines": 6 }), &[("pkg/a.go", &text)]), ["function@pkg/a.go:9"]);
    let at_limit = format!("package a\n\n{}", long("ok", 4));
    assert_eq!(run("size", json!({ "maxFunctionLines": 6 }), &[("pkg/a.go", &at_limit)]), Vec::<String>::new());
}

// health: `complexity` counts Go's branches, cases and operators.
#[test]
fn complexity_reports_a_tangled_go_function_and_passes_a_flat_one() {
    let tangled = "package a\n\nfunc f(a, b, c, d, e, g int) int {\n\tif a > 0 && b > 0 && c > 0 && d > 0 {\n\t\tfor i := 0; i < a; i++ {\n\t\t\tswitch i {\n\t\t\tcase 1:\n\t\t\t\tif d > 0 {\n\t\t\t\t\tif e > 0 {\n\t\t\t\t\t\treturn g\n\t\t\t\t\t}\n\t\t\t\t}\n\t\t\t}\n\t\t}\n\t}\n\treturn 0\n}\n";
    let found = one("complexity", tangled);
    for rule in ["parameters", "conditional", "nesting"] {
        assert!(found.iter().any(|f| f.starts_with(rule)), "{rule}: {found:?}");
    }
    // The same decisions, flat and with an else-if chain: nothing over a limit.
    let flat = "package a\n\nfunc f(a, b int) int {\n\tif a > 0 && b > 0 {\n\t\treturn 1\n\t} else if a < 0 {\n\t\treturn 2\n\t} else if b < 0 {\n\t\treturn 3\n\t}\n\treturn 0\n}\n";
    assert_eq!(one("complexity", flat), Vec::<String>::new());
}

// health: `stubs` reads Go's not-implemented panic.
#[test]
fn stubs_reports_a_not_implemented_panic_and_passes_another_panic() {
    assert_eq!(one("stubs", "package a\n\nfunc Load() error {\n\tpanic(\"not implemented\")\n}\n").len(), 1);
    assert_eq!(
        one("stubs", "package a\n\nfunc Load() error {\n\tpanic(\"unreachable: \" + state)\n}\n"),
        Vec::<String>::new()
    );
}

// modules: `layers` matches a Go import's path.
#[test]
fn layers_reports_a_forbidden_go_import_and_passes_a_permitted_one() {
    let settings = json!({ "rules": [{ "name": "handlers do not touch the store", "files": ["internal/http/**"], "forbid": ["/internal/store$"] }] });
    let bad = "package http\n\nimport (\n\t\"fmt\"\n\t\"example.com/app/internal/store\"\n)\n";
    let good = "package http\n\nimport (\n\t\"fmt\"\n\t\"example.com/app/internal/store/api\"\n)\n\nvar s = \"example.com/app/internal/store\"\n";
    let found = run("layers", settings.clone(), &[("internal/http/a.go", bad), ("internal/http/b.go", good)]);
    assert_eq!(found, ["forbidden-import@internal/http/a.go:5"]);
}

// modules: `calls` reads Go code with its strings and comments blanked.
#[test]
fn calls_reports_a_go_call_outside_its_files_and_passes_one_in_a_string_or_a_comment() {
    let settings = json!({ "rules": [{ "name": "HTTP through the client", "pattern": "\\bhttp\\.Get\\(", "allowedIn": ["internal/client/**"], "languages": ["go"] }] });
    let text = "package a

var r, err = http.Get(url)

// http.Get( in a comment
var s = \"http.Get(\"
var t = `http.Get(`
";
    let found = run("calls", settings, &[("internal/a/a.go", text), ("internal/client/c.go", text)]);
    assert_eq!(found, ["outside-boundary@internal/a/a.go:3"]);
}

// text: `escape-hatches` reads Go's directives and `unsafe`.
#[test]
fn escape_hatches_reports_go_directives_and_passes_their_words_in_prose() {
    let bad = "package a\n\nimport \"unsafe\"\n\nvar x = 1 //nolint\n";
    let found = one("escape-hatches", bad);
    assert_eq!(found.len(), 2, "{found:?}");
    let good = "package a\n\n// Run golangci-lint; see nolint in the docs.\nvar x = \"//nolint\"\n";
    assert_eq!(one("escape-hatches", good), Vec::<String>::new());
}

// text: `env` reads `os.Getenv`, and places it against the boundary.
#[test]
fn env_reports_a_go_environment_read_and_passes_one_inside_the_boundary() {
    let read = "package a\n\nvar url = os.Getenv(\"API_URL\")\n";
    let settings = json!({ "boundary": ["internal/config/**"] });
    let found = run("env", settings.clone(), &[("internal/db/a.go", read)]);
    assert!(found.contains(&"outside-boundary@internal/db/a.go:3".to_owned()), "{found:?}");
    // Inside it the read is where it belongs; `undeclared` is about the
    // variable, not the file, and is not this capability's.
    let inside = run("env", settings, &[("internal/config/a.go", read)]);
    assert!(inside.iter().all(|f| !f.starts_with("outside-boundary")), "{inside:?}");
}

// text: `config-in-code` reads a Go literal assigned to a secret's name.
#[test]
fn config_in_code_reports_a_go_secret_and_passes_a_secret_read_from_the_environment() {
    let bad = "package a\n\nconst apiKey = \"abcd1234\"\n";
    assert!(!one("config-in-code", bad).is_empty());
    let good =
        "package a\n\nvar apiKey = os.Getenv(\"API_KEY\")\n\nfunc prod(env string) bool { return env == \"\" }\n";
    assert_eq!(one("config-in-code", good), Vec::<String>::new());
}

// text: `error-handling` reads Go's dropped errors, not in tests.
#[test]
fn error_handling_reports_a_dropped_go_error_and_passes_one_handed_on() {
    let bad = "package a\n\nfunc f() error {\n\tif err := g(); err != nil {\n\t}\n\treturn nil\n}\n";
    assert_eq!(one("error-handling", bad), ["swallowed@pkg/a.go:4"]);
    let good = "package a\n\nfunc f() error {\n\tif err := g(); err != nil {\n\t\treturn fmt.Errorf(\"g: %w\", err)\n\t}\n\treturn nil\n}\n";
    assert_eq!(one("error-handling", good), Vec::<String>::new());
    assert_eq!(run("error-handling", json!({}), &[("pkg/a_test.go", bad)]), Vec::<String>::new());
}

const TESTS: &str = "package a\n\nimport \"testing\"\n\nfunc TestLoad(t *testing.T) {\n\tif got := Load(); got != 1 {\n\t\tt.Errorf(\"got %d\", got)\n\t}\n}\n\nfunc TestRuns(t *testing.T) {\n\tLoad()\n}\n\nfunc TestWaits(t *testing.T) {\n\ttime.Sleep(2 * time.Second)\n\tgot := Load()\n\trequire.Equal(t, got, got)\n}\n\nfunc helper(t *testing.T) {\n\tLoad()\n}\n";

// testing: `test-count` floors a `_test.go` file's tests; a helper is not one.
#[test]
fn test_count_floors_the_go_tests_and_not_the_helpers() {
    let floors: Vec<u64> = outputs("test-count", json!({}), &[("pkg/a_test.go", TESTS), ("pkg/a.go", TESTS)])
        .into_iter()
        .filter_map(|o| match o {
            Output::Floor { file, value, .. } if file == "pkg/a_test.go" => Some(value),
            Output::Floor { file, .. } => panic!("{file} is not a test file"),
            _ => None,
        })
        .collect();
    assert_eq!(floors, [3]);
}

// testing: `test-assertions` finds the test that asserts nothing.
#[test]
fn test_assertions_reports_a_go_test_that_asserts_nothing_and_passes_one_that_does() {
    let found = run("test-assertions", json!({}), &[("pkg/a_test.go", TESTS)]);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].ends_with(":11"), "{found:?}");
}

// testing: `test-sleeps` finds `time.Sleep`, not a zero one.
#[test]
fn test_sleeps_reports_a_go_sleep_and_passes_a_zero_one() {
    assert_eq!(run("test-sleeps", json!({}), &[("pkg/a_test.go", TESTS)]).len(), 1);
    let yields = "package a\n\nfunc TestA(t *testing.T) {\n\ttime.Sleep(0)\n\tt.Fail()\n}\n";
    assert_eq!(run("test-sleeps", json!({}), &[("pkg/a_test.go", yields)]), Vec::<String>::new());
}

// testing: `test-tautology` finds testify's `Equal` of a value with itself.
#[test]
fn test_tautology_reports_a_go_self_equality_and_passes_want_against_got() {
    let found = run("test-tautology", json!({}), &[("pkg/a_test.go", TESTS)]);
    assert_eq!(found, ["self-equal@pkg/a_test.go:18"]);
    let fine = "package a\n\nfunc TestA(t *testing.T) {\n\tassert.Equal(t, 1, Load())\n}\n";
    assert_eq!(run("test-tautology", json!({}), &[("pkg/a_test.go", fine)]), Vec::<String>::new());
}

// testing: `property-runs` reads `testing/quick`'s `MaxCount`.
#[test]
fn property_runs_reports_a_low_go_max_count_and_passes_one_at_the_floor() {
    let test = |n: u32| {
        format!(
            "package a\n\nfunc TestA(t *testing.T) {{\n\tif err := quick.Check(f, &quick.Config{{MaxCount: {n}}}); err != nil {{\n\t\tt.Error(err)\n\t}}\n}}\n"
        )
    };
    let low = run("property-runs", json!({}), &[("pkg/a_test.go", &test(10))]);
    assert_eq!(low, ["few-runs@pkg/a_test.go:4"]);
    assert_eq!(run("property-runs", json!({}), &[("pkg/a_test.go", &test(100))]), Vec::<String>::new());
}
