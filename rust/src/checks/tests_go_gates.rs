//! The checks that read Go's `gates` and `dispatch` capabilities: each with a
//! planted violation in Go and the nearest Go that must pass. What each
//! capability finds is tested in the pack (`lang/go/tests_gates.rs`).
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::{Value, json};

use super::context::{Ctx, SourceFile};
use super::finding::Scope;
use super::{Check, Output, by_id};
use crate::lang::pack_of;

fn file(rel: &str, text: &str) -> SourceFile {
    let is_test = rel.ends_with("_test.go");
    SourceFile::new(PathBuf::from(rel), rel.to_owned(), pack_of(rel).unwrap(), is_test, Scope::Runtime, text.to_owned())
}

/// A directory holding the files no pack reads (a CI workflow), removed on drop.
struct Root(PathBuf);

impl Drop for Root {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `rule:key=measure@file:line` for each finding of check `id`; `others`
/// are written to disk for the check to read, as a CI file is.
fn run_with(id: &str, files: &[(&str, &str)], others: &[(&str, &str)]) -> Vec<String> {
    static N: AtomicUsize = AtomicUsize::new(0);
    let root = Root(std::env::temp_dir().join(format!(
        "tidemark-go-gates-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    )));
    for (rel, text) in others {
        let abs = root.0.join(rel);
        std::fs::create_dir_all(abs.parent().unwrap()).unwrap();
        std::fs::write(abs, text).unwrap();
    }
    let listed: Vec<String> = others.iter().map(|(rel, _)| (*rel).to_owned()).collect();
    let check: &dyn Check = by_id(id).unwrap();
    let files: Vec<SourceFile> = files.iter().map(|(rel, text)| file(rel, text)).collect();
    let ctx = Ctx { others: &listed, ..Ctx::new(Path::new(&root.0), &files) };
    let Value::Object(settings) = json!({}) else { panic!("settings must be an object") };
    assert_eq!(check.validate(&settings), Ok(()), "{id}");
    let mut out: Vec<String> = check
        .run(&ctx, &settings)
        .into_iter()
        .filter_map(|o| match o {
            Output::Finding(f) => {
                Some(format!("{}:{}={}@{}:{}", f.rule, f.key, f.measure.unwrap_or(0), f.file, f.line))
            }
            _ => None,
        })
        .collect();
    out.sort();
    out
}

fn run(id: &str, files: &[(&str, &str)]) -> Vec<String> {
    run_with(id, files, &[])
}

const GATED: &str = "package db\n\nimport (\n\t\"os\"\n\t\"testing\"\n)\n\n\
func needDB(t *testing.T) string {\n\turl := os.Getenv(\"DATABASE_URL\")\n\tif url == \"\" {\n\t\tt.Skip(\"no db\")\n\t}\n\treturn url\n}\n\n\
func TestRows(t *testing.T) {\n\tneedDB(t)\n}\n\nfunc TestTenants(t *testing.T) {\n\tneedDB(t)\n}\n\n\
func TestLake(t *testing.T) {\n\tif _, ok := os.LookupEnv(\"LAKE_URL\"); !ok {\n\t\tt.SkipNow()\n\t}\n}\n\n\
func TestSlow(t *testing.T) {\n\tif testing.Short() {\n\t\tt.Skip(\"slow\")\n\t}\n}\n";

const TAGGED: &str = "//go:build integration\n\npackage db\n\nimport \"testing\"\n\n\
func TestA(t *testing.T) {}\n\nfunc TestB(t *testing.T) {}\n";

// gates.skips: `dark-tests` reads a Go test's env-gated skip and a build tag.
#[test]
fn dark_tests_reports_go_tests_behind_a_variable_or_a_tag_no_ci_file_names() {
    let files = [("db/db_test.go", GATED), ("db/it_test.go", TAGGED)];
    assert_eq!(
        run("dark-tests", &files),
        [
            "env-gate:DATABASE_URL=2@db/db_test.go:10",
            "env-gate:LAKE_URL=1@db/db_test.go:25",
            "env-gate:integration=2@db/it_test.go:1",
        ]
    );
}

#[test]
fn dark_tests_passes_go_tests_ci_runs_and_a_short_mode_skip() {
    let files = [("db/db_test.go", GATED), ("db/it_test.go", TAGGED)];
    let workflow = "jobs:\n  test:\n    env:\n      DATABASE_URL: postgres://ci\n      LAKE_URL: s3://ci\n    steps:\n      - run: go test -tags integration ./...\n";
    assert_eq!(run_with("dark-tests", &files, &[(".github/workflows/ci.yml", workflow)]), Vec::<String>::new());
}

const AUTH: &str = "package auth\n\nfunc Check(r *Request) error {\n\trequireAdmin(r)\n\treturn nil\n}\n";

// gates.reads: `source-pins` reads a Go test that asserts on a Go file's text.
#[test]
fn source_pins_reports_a_go_test_asserting_on_a_runtime_files_text() {
    let test = "package auth\n\nfunc TestCheckIsGuarded(t *testing.T) {\n\tsrc, err := os.ReadFile(\"auth.go\")\n\
\tif err != nil {\n\t\tt.Fatal(err)\n\t}\n\tif !strings.Contains(string(src), \"requireAdmin(r)\") {\n\t\tt.Error(\"unguarded\")\n\t}\n\
\tassert.Contains(t, string(src), \"return nil\")\n}\n";
    let files = [("auth/auth.go", AUTH), ("auth/auth_test.go", test)];
    assert_eq!(run("source-pins", &files), ["pin:auth/auth.go=2@auth/auth_test.go:8"]);
}

#[test]
fn source_pins_passes_a_go_ban_a_fixture_and_a_walk() {
    let test = "package auth\n\nfunc TestNoDebug(t *testing.T) {\n\tsrc, _ := os.ReadFile(\"auth.go\")\n\
\tif strings.Contains(string(src), \"println(\") {\n\t\tt.Error(\"debug left in\")\n\t}\n\
\trequire.NotContains(t, string(src), \"TODO\")\n\tin, _ := os.ReadFile(\"testdata/in_test.go\")\n\
\tassert.Contains(t, string(in), \"x\")\n\t_ = filepath.WalkDir(\".\", func(p string, d fs.DirEntry, err error) error {\n\
\t\tb, _ := os.ReadFile(p)\n\t\tassert.Contains(t, string(b), \"auth.go\")\n\t\treturn nil\n\t})\n}\n";
    let files = [("auth/auth.go", AUTH), ("auth/auth_test.go", test), ("auth/testdata/in_test.go", "package x\n")];
    assert_eq!(run("source-pins", &files), Vec::<String>::new());
}

// gates.imports is unset for Go (see lang/go/gates.rs): a package only a
// test imports is not reported, by design, rather than every package.
#[test]
fn test_only_code_reads_no_go() {
    let files = [
        ("legacy/legacy.go", "package legacy\n\nfunc Old() {}\n"),
        (
            "app/app_test.go",
            "package app\n\nimport \"example.com/m/legacy\"\n\nfunc TestOld(t *testing.T) { legacy.Old() }\n",
        ),
    ];
    assert_eq!(run("test-only-code", &files), Vec::<String>::new());
}

/// `n` Go files, each switching on `subject` over `cases`.
fn switches(n: usize, subject: &str, cases: &[&str]) -> Vec<(String, String)> {
    (0..n)
        .map(|i| {
            let arms: String = cases.iter().map(|c| format!("\tcase {c}:\n\t\treturn {i}\n")).collect();
            (
                format!("cmd/m{i}.go"),
                format!(
                    "package cmd\n\nfunc F{i}(c *Cmd) int {{\n\tswitch {subject} {{\n{arms}\t}}\n\treturn -1\n}}\n"
                ),
            )
        })
        .collect()
}

fn borrowed(files: &[(String, String)]) -> Vec<(&str, &str)> {
    files.iter().map(|(r, t)| (r.as_str(), t.as_str())).collect()
}

// dispatch: `tag-dispatch` reads a Go switch on string tags.
#[test]
fn tag_dispatch_reports_a_go_switch_on_one_vocabulary_spread_over_files() {
    let files = switches(3, "c.Name", &["\"add\"", "\"list\"", "\"rm\""]);
    assert_eq!(
        run("tag-dispatch", &borrowed(&files)),
        ["branch:add|list|rm=1@cmd/m0.go:4", "branch:add|list|rm=1@cmd/m1.go:4", "branch:add|list|rm=1@cmd/m2.go:4",]
    );
}

#[test]
fn tag_dispatch_passes_a_go_switch_in_one_file_and_one_on_constants() {
    let one = switches(1, "c.Name", &["\"add\"", "\"list\"", "\"rm\""]);
    assert_eq!(run("tag-dispatch", &borrowed(&one)), Vec::<String>::new());
    let constants = switches(3, "c.Op", &["OpAdd", "OpList", "OpRm"]);
    assert_eq!(run("tag-dispatch", &borrowed(&constants)), Vec::<String>::new());
}
