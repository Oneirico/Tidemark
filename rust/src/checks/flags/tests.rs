use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use super::{Flags, ID};
use crate::checks::Check;
use crate::engine::run::{RunOptions, run_checks};

struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const SETTINGS: &str = r#"{ "defined": ["config/flags.json"], "read": "flag\\(\"([\\w.-]+)\"\\)" }"#;

fn findings(code: &str, settings: &str) -> Vec<String> {
    findings_in("src/app.ts", code, settings)
}

fn findings_in(rel: &str, code: &str, settings: &str) -> Vec<String> {
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::SeqCst);
    let repo = Repo(std::env::temp_dir().join(format!("tidemark-flags-{}-{n}", std::process::id())));
    let _ = std::fs::remove_dir_all(&repo.0);
    let config = format!(r#"{{ "checks": {{ "{ID}": {settings} }} }}"#);
    let files = [
        ("config/flags.json", r#"{ "$schema": "x", "a": true, "b": false }"#),
        (rel, code),
        (".tidemark/config.json", config.as_str()),
    ];
    for (rel, text) in files {
        let path = repo.0.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let options = RunOptions { only: Some(vec![ID.to_owned()]), ..RunOptions::default() };
    let run = run_checks(&repo.0, &options).unwrap();
    run.findings.into_iter().map(|f| format!("{}:{} {}", f.file, f.line, f.key)).collect()
}

#[test]
fn a_flag_never_read_and_a_flag_never_defined_fail() {
    let code = "export const x = flag(\"a\");\n// flag(\"b\") is only a comment\nexport const y = flag(\"c\");\n";
    assert_eq!(findings(code, SETTINGS), ["config/flags.json:0 unread:b", "src/app.ts:3 undefined:c"]);
}

#[test]
fn every_flag_read_and_defined_or_no_settings_passes() {
    let code = "export const x = flag(\"a\") && flag(\"b\");\n";
    assert_eq!(findings(code, SETTINGS), Vec::<String>::new());
    assert_eq!(findings("export const y = flag(\"c\");\n", "{}"), Vec::<String>::new(), "off until set");
}

#[test]
fn a_misspelt_setting_is_refused() {
    for settings in [serde_json::json!({ "reads": "x" }), serde_json::json!({ "read": "(" })] {
        assert!(Flags.validate(settings.as_object().unwrap()).is_err(), "{settings}");
    }
}

#[test]
fn a_flag_only_a_components_markup_reads_is_read() {
    let page = "---\n// flag(\"b\")\n---\n{flag(\"a\") && <p />}\n";
    assert_eq!(findings_in("src/page.astro", page, SETTINGS), ["config/flags.json:0 unread:b"]);
}
