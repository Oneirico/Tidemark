use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use super::ID;
use crate::engine::run::{RunOptions, run_checks};

struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn record(status: &str, extra: &str) -> String {
    format!("# ADR\n\n**Status:** {status}\n{extra}\n## Decision\n\nWe do it.\n")
}

/// `file rule key advisory`, for a repository with these records and `layers` rules naming `decision`s.
fn findings(records: &[(&str, String)], named: &[&str], settings: &str) -> Vec<String> {
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::SeqCst);
    let repo = Repo(std::env::temp_dir().join(format!("tidemark-enforced-{}-{n}", std::process::id())));
    let _ = std::fs::remove_dir_all(&repo.0);
    let rules: Vec<String> = named
        .iter()
        .map(|d| format!(r#"{{ "name": "r-{d}", "files": ["src/**"], "forbid": ["^x$"], "decision": "{d}" }}"#))
        .collect();
    let config = format!(
        r#"{{ "documents": {{ "decisions": {{ "files": ["docs/adr/*.md"] }} }},
             "checks": {{ "layers": {{ "rules": [{}] }}, "{ID}": {settings} }} }}"#,
        rules.join(",")
    );
    let mut files =
        vec![("src/a.ts".to_owned(), "export {};\n".to_owned()), (".tidemark/config.json".to_owned(), config)];
    files.extend(records.iter().map(|(rel, text)| ((*rel).to_owned(), text.clone())));
    for (rel, text) in &files {
        let path = repo.0.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let options = RunOptions { only: Some(vec![ID.to_owned()]), ..RunOptions::default() };
    let run = run_checks(&repo.0, &options).unwrap();
    run.findings.into_iter().map(|f| format!("{} {} {} {}", f.file, f.rule, f.key, f.advisory)).collect()
}

#[test]
fn an_accepted_decision_no_rule_names_is_reported_when_asked() {
    let records = [
        ("docs/adr/a.md", record("Accepted", "")),
        ("docs/adr/b.md", record("Accepted", "")),
        ("docs/adr/c.md", record("Accepted", "**Enforced:** no — a process decision\n")),
        ("docs/adr/d.md", record("Proposed", "")),
    ];
    let got = findings(&records, &["docs/adr/a.md"], r#"{ "unenforced": true }"#);
    assert_eq!(got, ["docs/adr/b.md unenforced unenforced true"]);
    assert_eq!(findings(&records, &["docs/adr/a.md"], "{}"), Vec::<String>::new(), "off by default");
}

#[test]
fn a_rule_naming_a_record_that_no_longer_stands_fails() {
    let records =
        [("docs/adr/a.md", record("Accepted", "")), ("docs/adr/old.md", record("Superseded by [A](a.md)", ""))];
    let got = findings(&records, &["docs/adr/a.md", "docs/adr/old.md", "docs/adr/gone.md"], "{}");
    assert_eq!(
        got,
        [
            ".tidemark/config.json stale-enforcement stale-enforcement:docs/adr/gone.md false",
            ".tidemark/config.json stale-enforcement stale-enforcement:docs/adr/old.md false",
        ]
    );
}

#[test]
fn decision_is_a_string_on_a_rule() {
    use crate::checks::Check;
    use crate::checks::layers::Layers;
    let rule =
        |d: serde_json::Value| serde_json::json!({ "rules": [{ "files": ["a/**"], "forbid": ["x"], "decision": d }] });
    assert!(Layers.validate(rule(serde_json::json!("docs/adr/a.md")).as_object().unwrap()).is_ok());
    assert!(Layers.validate(rule(serde_json::json!(3)).as_object().unwrap()).is_err());
}
