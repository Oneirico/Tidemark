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
