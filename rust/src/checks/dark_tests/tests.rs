use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;
use crate::checks::finding::Scope as FileScope;

/// A repository on disk: source files go to the check as the engine would
/// hand them over (tests by path), the rest are only on disk.
struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn repo(files: &[(&str, &str)]) -> (Repo, Vec<SourceFile>) {
    static N: AtomicUsize = AtomicUsize::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!("tidemark-dark-{}-{n}", std::process::id()));
    let mut sources = Vec::new();
    for (rel, text) in files {
        let abs = root.join(rel);
        std::fs::create_dir_all(abs.parent().unwrap()).unwrap();
        std::fs::write(&abs, text).unwrap();
        if let Some(pack) = crate::lang::pack_of(rel) {
            let is_test = rel.starts_with("test/") || rel.starts_with("tests/");
            sources.push(SourceFile::new(
                abs,
                (*rel).to_owned(),
                pack,
                is_test,
                FileScope::Runtime,
                (*text).to_owned(),
            ));
        }
    }
    (Repo(root), sources)
}

fn keys(files: &[(&str, &str)], settings: serde_json::Value) -> Vec<String> {
    let (repo, sources) = repo(files);
    let (others, own_domains) = crate::checks::escape_hatches::testkit::run_extras(files);
    let ctx = Ctx { others: &others, own_domains: &own_domains, ..Ctx::new(&repo.0, &sources) };
    let settings = settings.as_object().cloned().unwrap_or_default();
    assert_eq!(DarkTests.validate(&settings), Ok(()));
    let mut out: Vec<String> = DarkTests
        .run(&ctx, &settings)
        .into_iter()
        .filter_map(|o| match o {
            Output::Finding(f) => Some(format!("{}:{}:{}={}", f.file, f.rule, f.key, f.measure.unwrap_or(0))),
            _ => None,
        })
        .collect();
    out.sort();
    out
}

fn none() -> serde_json::Value {
    serde_json::json!({})
}

const WORKFLOW: &str = "jobs:\n  test:\n    env:\n      DATABASE_URL: postgres://ci\n";

const VERSIONS: &str = "ADMIN = os.environ.get(\"VERSIONS_ADMIN_URL\")\npytestmark = pytest.mark.skipif(not ADMIN, reason=\"needs VERSIONS_ADMIN_URL\")\ndef test_one():\n    assert 1\ndef test_two():\n    assert 2\n";

const MARKS: &str = r#"needs_lake = pytest.mark.skipif(not __import__("test_versions").ADMIN, reason="x")
@needs_lake
def test_a():
    assert 1
@needs_lake
class TestLake:
    def test_x(self):
        assert 1
    def test_y(self):
        assert 1
def test_b():
    assert 1
@pytest.mark.skipif("READER_URL" not in os.environ, reason="x")
def test_c():
    assert 1
def test_d():
    if not os.getenv("TOKEN_X"):
        pytest.skip("no token")
    assert 1
"#;

#[test]
fn python_tests_behind_a_variable_no_ci_file_sets_are_counted_and_one_ci_sets_is_not() {
    let files = [
        (".github/workflows/ci.yml", WORKFLOW),
        ("tests/test_versions.py", VERSIONS),
        ("tests/test_marks.py", MARKS),
        (
            "tests/test_db.py",
            "DB = os.environ.get(\"DATABASE_URL\")\n@pytest.mark.skipif(not DB, reason=\"db\")\ndef test_rows():\n    assert 1\n",
        ),
        // Skipped when the variable is SET: that runs wherever it is not, so it is not dark.
        (
            "tests/test_flag.py",
            "@pytest.mark.skipif(os.environ.get(\"FAST\"), reason=\"x\")\ndef test_slow():\n    assert 1\n",
        ),
    ];
    assert_eq!(
        keys(&files, none()),
        [
            "tests/test_marks.py:env-gate:READER_URL=1",
            "tests/test_marks.py:env-gate:TOKEN_X=1",
            "tests/test_marks.py:env-gate:VERSIONS_ADMIN_URL=3",
            "tests/test_versions.py:env-gate:VERSIONS_ADMIN_URL=2",
        ]
    );
}

#[test]
fn python_names_imported_from_another_test_module_carry_their_variable() {
    let files = [
        ("tests/test_versions.py", VERSIONS),
        (
            "tests/test_more.py",
            "from tests.test_versions import ADMIN as A\n@pytest.mark.skipif(A is None, reason=\"x\")\ndef test_m():\n    assert 1\n",
        ),
    ];
    assert_eq!(
        keys(&files, none()),
        ["tests/test_more.py:env-gate:VERSIONS_ADMIN_URL=1", "tests/test_versions.py:env-gate:VERSIONS_ADMIN_URL=2"]
    );
}

#[test]
fn a_fixture_that_skips_holds_back_every_test_taking_it() {
    let text = "@pytest.fixture\ndef db():\n    if \"DB_URL\" not in os.environ:\n        pytest.skip(\"no db\")\n    return 1\ndef test_a(db):\n    assert db\ndef test_b(db, tmp):\n    assert db\ndef test_c():\n    assert 1\n";
    assert_eq!(keys(&[("tests/test_fix.py", text)], none()), ["tests/test_fix.py:env-gate:DB_URL=2"]);
}

const JS: &str = r#"const DB = process.env.DATABASE_URL;
const LIVE = process.env.LIVE_URL;
const skipLive = !LIVE && "needs LIVE_URL";
test("db", { skip: !DB && "db" }, () => { assert.ok(1); });
test("live", { skip: skipLive }, () => { assert.ok(1); });
describe("lake", { skip: process.env.LAKE_URL ? false : "lake" }, () => {
  test("one", () => { assert.ok(1); });
  test("two", () => { assert.ok(1); });
});
test("in CI only", { skip: !process.env.CI }, () => { assert.ok(1); });
"#;

#[test]
fn javascript_skip_options_and_flags_built_from_a_variable() {
    let files = [
        (".github/workflows/ci.yml", WORKFLOW),
        ("dev/test-db.mjs", "process.env.LAKE_URL = await startLake();\n"),
        ("test/a.test.ts", JS),
    ];
    assert_eq!(keys(&files, none()), ["test/a.test.ts:env-gate:LAKE_URL=2", "test/a.test.ts:env-gate:LIVE_URL=1"]);
    // A runner script the repository lists as CI sets LAKE_URL.
    let listed = serde_json::json!({ "ci": ["dev/test-db.mjs"] });
    assert_eq!(keys(&files, listed), ["test/a.test.ts:env-gate:LIVE_URL=1"]);
}

#[test]
fn javascript_skip_if_and_a_test_that_skips_itself() {
    let text = r#"describe.skipIf(!import.meta.env.STAGE_URL)("stage", () => {
  it("a", () => { expect(1).toBe(1); });
  it.each([1, 2])("b %i", (n) => { expect(n).toBeTruthy(); });
});
test("token", (t) => {
  if (process.env.TOKEN === undefined) return t.skip();
  assert.ok(1);
});
test("set skips", { skip: process.env.FAST ? "fast" : false }, () => {});
test.skipIf(process.env.SLOW)("not dark", () => {});
"#;
    assert_eq!(
        keys(&[("test/b.test.js", text)], none()),
        ["test/b.test.js:env-gate:STAGE_URL=2", "test/b.test.js:env-gate:TOKEN=1"]
    );
}

#[test]
fn a_fallback_that_is_itself_unset_still_skips_and_a_real_default_does_not() {
    let text = "const A = process.env.A_URL ?? \"\";\nconst B = process.env.B_URL || \"http://localhost\";\ntest(\"a\", { skip: !A }, () => {});\ntest(\"b\", { skip: !B }, () => {});\n";
    assert_eq!(keys(&[("test/c.test.ts", text)], none()), ["test/c.test.ts:env-gate:A_URL=1"]);
}

#[test]
fn julia_tests_inside_an_if_on_the_environment() {
    let text = "if haskey(ENV, \"SOLVER_LICENSE\")\n    @test solve(1) == 1\n    @test solve(2) == 2\nelse\n    @test fallback()\nend\n@test true_thing()\n";
    assert_eq!(keys(&[("test/runtests.jl", text)], none()), ["test/runtests.jl:env-gate:SOLVER_LICENSE=2"]);
}

#[test]
fn julia_a_branch_taken_when_the_variable_is_unset_is_not_dark() {
    // The line scanner reported any `if` that mentioned ENV; this one runs
    // its tests exactly where the variable is missing, CI included.
    let text = "if !haskey(ENV, \"SOLVER_LICENSE\")\n    @test solve(1) == 1\nend\n";
    assert_eq!(keys(&[("test/runtests.jl", text)], none()), Vec::<String>::new());
}

#[test]
fn a_platform_variable_and_runtime_code_are_not_reported() {
    let files = [
        ("test/ci.test.ts", "test(\"x\", { skip: !process.env.GITHUB_TOKEN }, () => {});\n"),
        ("src/app.ts", "test(\"x\", { skip: !process.env.NOT_A_TEST }, () => {});\n"),
    ];
    assert_eq!(keys(&files, none()), Vec::<String>::new());
}

#[test]
fn a_ci_file_names_the_variable_only_as_a_whole_word() {
    let files = [
        (".gitlab-ci.yml", "variables:\n  DB_URL_OLD: x\n"),
        ("test/d.test.ts", "test(\"d\", { skip: !process.env.DB_URL }, () => {});\n"),
    ];
    assert_eq!(keys(&files, none()), ["test/d.test.ts:env-gate:DB_URL=1"]);
}

#[test]
fn settings_are_checked() {
    let mut s = serde_json::Map::new();
    s.insert("ci".into(), serde_json::json!(["a.yml"]));
    assert_eq!(DarkTests.validate(&s), Ok(()));
    s.insert("ci".into(), serde_json::json!("a.yml"));
    assert_eq!(DarkTests.validate(&s), Err("ci: must be an array of strings".to_owned()));
    s.clear();
    s.insert("cis".into(), serde_json::json!([]));
    assert_eq!(DarkTests.validate(&s), Err("cis: unknown setting".to_owned()));
}

#[test]
fn a_module_is_named_by_its_stem() {
    assert_eq!(stem("test/db.test.ts"), "db");
    assert_eq!(stem("tests/test_versions.py"), "test_versions");
    assert_eq!(stem("test_versions"), "test_versions");
    assert_eq!(stem("./helpers.spec.mjs"), "helpers");
}

#[test]
fn the_ci_glob_matches_as_the_engine_does() {
    let m = |p: &str, g: &str| crate::checks::glob::matches_any(p, &[g.to_owned()]);
    assert!(m(".github/workflows/ci.yml", ".github/workflows/**"));
    assert!(m("ci/Jenkinsfile", "Jenkinsfile"));
    assert!(!m("x.github/workflows/ci.yml", ".github/workflows/**"));
    assert!(m("dev/test-db.mjs", "dev/*.mjs"));
    assert!(!m("dev/a/test-db.mjs", "dev/*.mjs"));
    assert!(m("a/b.yml", "a/?.yml"));
}

const RUST_TESTS: &str = "#[test]\nfn rows() {\n    let Ok(url) = std::env::var(\"DATABASE_URL\") else { return };\n}\n\
#[test]\nfn lake() {\n    if env::var(\"LAKE_URL\").is_err() {\n        eprintln!(\"no lake\");\n        return;\n    }\n}\n\
#[test]\n#[ignore]\nfn slow() {}\n#[test]\n#[ignore = \"needs network\"]\nfn remote() {}\n\
fn url() -> Option<String> {\n    if env::var(\"HELPER_URL\").is_err() { return None; }\n    None\n}\n";

#[test]
fn rust_an_early_return_on_an_unset_variable_and_a_bare_ignore_are_gates_and_a_reasoned_ignore_is_not() {
    let files = [(".github/workflows/ci.yml", WORKFLOW), ("tests/db.rs", RUST_TESTS)];
    assert_eq!(keys(&files, none()), ["tests/db.rs:env-gate:--ignored=1", "tests/db.rs:env-gate:LAKE_URL=1"]);
}

#[test]
fn rust_a_ci_file_that_runs_ignored_tests_lights_a_bare_ignore() {
    let workflow = "jobs:\n  test:\n    steps:\n      - run: cargo test -- --include-ignored\n";
    let files = [(".github/workflows/ci.yml", workflow), ("tests/db.rs", RUST_TESTS)];
    assert_eq!(keys(&files, none()), ["tests/db.rs:env-gate:DATABASE_URL=1", "tests/db.rs:env-gate:LAKE_URL=1"]);
}
