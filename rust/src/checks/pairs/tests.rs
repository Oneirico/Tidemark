use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use super::{ID, Pairs};
use crate::checks::Check;
use crate::engine::run::{RunOptions, RunResult, run_checks};

struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run(files: &[(&str, &str)], settings: &str) -> RunResult {
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::SeqCst);
    let repo = Repo(std::env::temp_dir().join(format!("tidemark-pairs-{}-{n}", std::process::id())));
    let _ = std::fs::remove_dir_all(&repo.0);
    let config = format!(r#"{{ "checks": {{ "{ID}": {settings} }} }}"#);
    let base = [("src/app.ts", "export const a = 1;\n"), (".tidemark/config.json", config.as_str())];
    for (rel, text) in base.iter().chain(files) {
        let path = repo.0.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let options = RunOptions { only: Some(vec![ID.to_owned()]), ..RunOptions::default() };
    run_checks(&repo.0, &options).unwrap()
}

/// `file:line key` of each finding.
fn findings(files: &[(&str, &str)], settings: &str) -> Vec<String> {
    run(files, settings).findings.into_iter().map(|f| format!("{}:{} {}", f.file, f.line, f.key)).collect()
}

/// Catalogue cases are files named by their id; a test names the case it proves.
const CASES: &str = r#"{ "rules": [ { "name": "cases-automated",
  "a": { "files": ["catalogue/*.md"], "names": "catalogue/(C-\\d+)", "in": "path" },
  "b": { "files": ["tests/**/*.ts"], "names": "\\bC-\\d+\\b" },
  "because": "a case no test runs is checked by hand" } ] }"#;

#[test]
fn a_case_no_test_names_is_unpaired_and_one_a_test_names_passes() {
    let files = [
        ("catalogue/C-1.md", "# Export a report\n"),
        ("catalogue/C-2.md", "# Import a file\n"),
        ("tests/export.test.ts", "test('C-1 exports', () => {});\n"),
    ];
    assert_eq!(findings(&files, CASES), ["catalogue/C-2.md:1 cases-automated|C-2"]);
}

#[test]
fn the_nearest_miss_a_name_in_a_file_outside_side_b_pairs_nothing() {
    // C-2 is named, but in source code, not in a test: still unpaired.
    let files = [("catalogue/C-2.md", "# Import\n"), ("src/import.ts", "// C-2\n")];
    assert_eq!(findings(&files, CASES), ["catalogue/C-2.md:1 cases-automated|C-2"]);
}

#[test]
fn names_read_from_text_are_found_on_their_line() {
    let settings = r#"{ "rules": [ { "name": "tables-classified",
      "a": { "files": ["migrations/*.sql"], "names": "(?i)create table (\\w+)" },
      "b": { "files": ["docs/classification.md"], "names": "`(\\w+)`" } } ] }"#;
    let files = [
        ("migrations/001.sql", "-- init\nCREATE TABLE users (id int);\ncreate table audit (id int);\n"),
        ("docs/classification.md", "# Data\n\n- `users`: personal\n"),
    ];
    assert_eq!(findings(&files, settings), ["migrations/001.sql:3 tables-classified|audit"]);
}

#[test]
fn a_name_alone_on_purpose_is_waived_with_a_reason() {
    let files =
        [("catalogue/C-3.md", "<!-- tidemark: allow pairs checked by a person each release -->\n# Visual layout\n")];
    let result = run(&files, CASES);
    assert!(result.findings.is_empty(), "{:?}", result.findings);
    assert_eq!(result.waived.get("pairs/unpaired"), Some(&1));
}

#[test]
fn the_paired_count_is_a_floor_per_rule() {
    let files = [("catalogue/C-1.md", "x\n"), ("catalogue/C-2.md", "x\n"), ("tests/a.test.ts", "// C-1 C-2\n")];
    let result = run(&files, CASES);
    assert_eq!(result.floors.get("pairs|.tidemark/config.json|cases-automated: paired"), Some(&2));
}

#[test]
fn a_misspelt_or_incomplete_rule_is_refused() {
    for bad in [
        serde_json::json!({ "rule": [] }),
        serde_json::json!({ "rules": [{ "a": { "files": ["x"], "names": "x" }, "b": { "files": ["y"], "names": "y" } }] }),
        serde_json::json!({ "rules": [{ "name": "r", "a": { "files": ["x"] }, "b": { "files": ["y"], "names": "y" } }] }),
        serde_json::json!({ "rules": [{ "name": "r", "a": { "files": ["x"], "names": "(" }, "b": { "files": ["y"], "names": "y" } }] }),
        serde_json::json!({ "rules": [{ "name": "r", "a": { "files": ["x"], "names": "x", "in": "body" }, "b": { "files": ["y"], "names": "y" } }] }),
        serde_json::json!({ "rules": [
            { "name": "r", "a": { "files": ["x"], "names": "x" }, "b": { "files": ["y"], "names": "y" } },
            { "name": "r", "a": { "files": ["x"], "names": "x" }, "b": { "files": ["y"], "names": "y" } } ] }),
    ] {
        assert!(Pairs.validate(bad.as_object().unwrap()).is_err(), "{bad}");
    }
}

/// A catalogue's handler names against the keys of the code's registry dict,
/// each way: a name on one side only, or a third spelling, is unpaired.
const CATALOGUE: &str = r#"{ "rules": [
  { "name": "catalogued-handlers-exist",
    "a": { "files": ["catalog.yaml"], "within": ["^verbs:", "^\\s*handlers:"], "names": "^\\s*(\\w+):" },
    "b": { "files": ["agent/handlers.py"], "within": ["^HANDLERS\\b"], "names": "^\\s*\"(\\w+)\"\\s*:" } },
  { "name": "handlers-catalogued",
    "a": { "files": ["agent/handlers.py"], "within": ["^HANDLERS\\b"], "names": "^\\s*\"(\\w+)\"\\s*:" },
    "b": { "files": ["catalog.yaml"], "within": ["^verbs:", "^\\s*handlers:"], "names": "^\\s*(\\w+):" } } ] }"#;

const YAML: &str = "\
verbs:
  handlers:
    search:
      summary: find things
    # retired: fetch
    open:
      summary: open one

  steps:
    plan:
      summary: not a handler
params:
  handlers:
    stale: {}
";

const PY: &str = "\
ALIASES = {
    \"lookup\": \"search\",
}

HANDLERS: dict[str, Handler] = {
    \"search\": search,
    # \"fetch\": fetch,
    \"open_one\": partial(
        open_,
        \"mode\": 1,
    ),
}
";

#[test]
fn catalogue_keys_and_registry_keys_pair_each_way_and_a_third_spelling_fails() {
    let files = [("catalog.yaml", YAML), ("agent/handlers.py", PY)];
    assert_eq!(
        findings(&files, CATALOGUE),
        ["catalog.yaml:6 catalogued-handlers-exist|open", "agent/handlers.py:8 handlers-catalogued|open_one"]
    );
}

#[test]
fn the_nearest_misses_other_blocks_and_nested_keys_are_not_names() {
    // `plan` (verbs.steps), `stale` (params.handlers), `summary` (under an
    // entry), `lookup` (another dict) and `mode` (inside a value) all look like
    // keys; none is a handler, so with them agreeing, nothing is unpaired.
    let py = PY.replace("open_one", "open");
    let result = run(&[("catalog.yaml", YAML), ("agent/handlers.py", &py)], CATALOGUE);
    assert!(result.findings.is_empty(), "{:?}", result.findings);
    assert_eq!(result.floors.get("pairs|.tidemark/config.json|catalogued-handlers-exist: paired"), Some(&2));
}

#[test]
fn a_within_that_finds_no_block_reads_no_names() {
    let files = [("catalog.yaml", "verbs:\n  steps:\n    plan: {}\n"), ("agent/handlers.py", PY)];
    assert_eq!(
        findings(&files, CATALOGUE),
        ["agent/handlers.py:8 handlers-catalogued|open_one", "agent/handlers.py:6 handlers-catalogued|search"]
    );
}

#[test]
fn a_within_on_paths_or_empty_or_misspelt_is_refused() {
    let b = serde_json::json!({ "files": ["y"], "names": "y" });
    for a in [
        serde_json::json!({ "files": ["x"], "names": "x", "in": "path", "within": ["^a:"] }),
        serde_json::json!({ "files": ["x"], "names": "x", "within": [] }),
        serde_json::json!({ "files": ["x"], "names": "x", "within": ["("] }),
        serde_json::json!({ "files": ["x"], "names": "x", "within": "^a:" }),
    ] {
        let bad = serde_json::json!({ "rules": [{ "name": "r", "a": a, "b": b }] });
        assert!(Pairs.validate(bad.as_object().unwrap()).is_err(), "{bad}");
    }
}
