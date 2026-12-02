use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use super::{ID, Versions};
use crate::checks::Check;
use crate::engine::run::{RunOptions, run_checks};

struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const SOURCES: &str = r#"{ "sources": [
  { "file": "Cargo.toml" }, { "file": "package.json" },
  { "file": "CHANGELOG.md", "pattern": "(?m)^## \\[(\\d+\\.\\d+\\.\\d+)\\]" },
  { "file": "README.md", "pattern": "@v(\\d+\\.\\d+\\.\\d+)" } ] }"#;

fn findings(readme: &str, changelog: &str, settings: &str) -> Vec<String> {
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::SeqCst);
    let repo = Repo(std::env::temp_dir().join(format!("tidemark-versions-{}-{n}", std::process::id())));
    let _ = std::fs::remove_dir_all(&repo.0);
    let config = format!(r#"{{ "checks": {{ "{ID}": {settings} }} }}"#);
    let files = [
        ("Cargo.toml", "[package]\nname = \"x\"\nversion = \"1.2.0\"\n\n[dependencies]\nserde = { version = \"1\" }\n"),
        ("crates/inner/Cargo.toml", "[package]\nversion = \"9.9.9\"\n"),
        ("package.json", r#"{ "name": "x", "version": "1.2.0" }"#),
        ("CHANGELOG.md", changelog),
        ("README.md", readme),
        (".tidemark/config.json", config.as_str()),
    ];
    for (rel, text) in files {
        let path = repo.0.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let options = RunOptions { only: Some(vec![ID.to_owned()]), ..RunOptions::default() };
    let run = run_checks(&repo.0, &options).unwrap();
    run.findings.into_iter().map(|f| format!("{} {}", f.file, f.rule)).collect()
}

const CHANGELOG: &str = "# Changelog\n\n## [Unreleased]\n\n## [1.2.0] — today\n\n## [1.1.0]\n";

#[test]
fn a_version_that_disagrees_or_is_not_read_fails() {
    assert_eq!(findings("uses: x@v1.1.0\n", CHANGELOG, SOURCES), ["README.md disagrees"]);
    assert_eq!(findings("no pin here\n", CHANGELOG, SOURCES), ["README.md unread"]);
}

#[test]
fn versions_that_agree_or_no_sources_pass() {
    assert_eq!(findings("uses: x@v1.2.0, later x@v1.1.0\n", CHANGELOG, SOURCES), Vec::<String>::new(), "first match");
    assert_eq!(findings("uses: x@v1.1.0\n", CHANGELOG, "{}"), Vec::<String>::new(), "off until set");
}

#[test]
fn a_misspelt_source_is_refused() {
    for settings in [
        serde_json::json!({ "source": [] }),
        serde_json::json!({ "sources": [{ "path": "a" }] }),
        serde_json::json!({ "sources": [{ "file": "a", "pattern": "(" }] }),
    ] {
        assert!(Versions.validate(settings.as_object().unwrap()).is_err(), "{settings}");
    }
}
