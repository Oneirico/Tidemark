use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use super::{ID, RequirementIds};
use crate::checks::Check;
use crate::engine::run::{RunOptions, run_checks};

struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `file rule key advisory`.
fn findings(files: &[(&str, &str)], settings: &str) -> Vec<String> {
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::SeqCst);
    let repo = Repo(std::env::temp_dir().join(format!("tidemark-req-ids-{}-{n}", std::process::id())));
    let _ = std::fs::remove_dir_all(&repo.0);
    let config = format!(r#"{{ "documents": {{ "specs": ["specs/**/*.md"] }}, "checks": {{ "{ID}": {settings} }} }}"#);
    let base =
        [("src/app.ts", "export const a = 1; // REQ-7 in code is not a test\n"), (".tidemark/config.json", &config)];
    for (rel, text) in base.iter().chain(files) {
        let path = repo.0.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let options = RunOptions { only: Some(vec![ID.to_owned()]), ..RunOptions::default() };
    let run = run_checks(&repo.0, &options).unwrap();
    run.findings.into_iter().map(|f| format!("{} {} {} {}", f.file, f.rule, f.key, f.advisory)).collect()
}

const SPEC: &str = "# Auth\n\n### REQ-1 Sign in\n\nREQ-5 in prose is not a requirement.\n\n- REQ-2: sign out\n\n## Removed requirements\n\n- REQ-3: magic links\n\n## Later\n\n- REQ-4: passkeys\n";
const TEST: &str = "import { test } from 'node:test';\n\ntest('REQ-1 signs in', () => {});\n// proves REQ-4\ntest('REQ-9 and REQ-3', () => {});\n";
const SETTINGS: &str = r#"{ "ids": "\\bREQ-\\d+\\b" }"#;

#[test]
fn an_untested_requirement_and_a_test_of_none_are_found() {
    let got = findings(&[("specs/auth.md", SPEC), ("test/auth.test.ts", TEST)], SETTINGS);
    assert_eq!(
        got,
        [
            "test/auth.test.ts unknown-requirement unknown-requirement:REQ-9 false",
            "test/auth.test.ts unknown-requirement unknown-requirement:REQ-3 false",
            "specs/auth.md untested untested:REQ-2 true",
        ]
    );
}

#[test]
fn every_requirement_tested_or_no_ids_set_passes() {
    let all = "test('REQ-1 REQ-2 REQ-4', () => {});\n";
    assert_eq!(findings(&[("specs/auth.md", SPEC), ("test/auth.test.ts", all)], SETTINGS), Vec::<String>::new());
    assert_eq!(findings(&[("specs/auth.md", SPEC), ("test/auth.test.ts", TEST)], "{}"), Vec::<String>::new());
    // A document that is not a spec holds no requirements; its ids are unknown to a test.
    let got = findings(&[("docs/auth.md", SPEC), ("test/auth.test.ts", all)], SETTINGS);
    assert_eq!(got.len(), 3, "{got:?}");
}

#[test]
fn a_misspelt_setting_is_refused() {
    for settings in [serde_json::json!({ "id": "x" }), serde_json::json!({ "ids": "(" })] {
        assert!(RequirementIds.validate(settings.as_object().unwrap()).is_err(), "{settings}");
    }
}
