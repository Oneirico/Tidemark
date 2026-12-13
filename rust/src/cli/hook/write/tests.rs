//! #88's "done when": a planted Markdown file outside the homes fails, in the
//! check and in the hook; one inside a home, and a declared generated one, pass.
use std::path::{Path, PathBuf};

use super::*;
use crate::checks::doc_homes::ID;
use crate::engine::run::{RunOptions, run_checks};

struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const HOMES: &str =
    r#"{"documents": {"homes": {"files": ["docs/arch/**", "**/README.md"], "generated": ["site/ref/**"]}}}"#;

fn repo(config: Option<&str>, files: &[&str]) -> Repo {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let root = std::env::temp_dir().join(format!("tidemark-doc-homes-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join(".tidemark")).unwrap();
    if let Some(config) = config {
        std::fs::write(root.join(".tidemark/config.json"), config).unwrap();
    }
    for rel in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "# A note\n").unwrap();
    }
    Repo(root)
}

fn code(root: &Path, path: &str) -> u8 {
    judge(root, path).code
}

#[test]
fn the_check_fails_a_planted_file_and_passes_a_home_and_a_generated_file() {
    // `docs/**` is excluded by default; the homes are judged regardless.
    let r = repo(
        Some(HOMES),
        &["docs/DRAFT-plan.md", "BRIEF.md", "docs/arch/adr-1.md", "pkg/README.md", "site/ref/api.md"],
    );
    let run = run_checks(&r.0, &RunOptions::default()).unwrap();
    let mut flagged: Vec<&str> = run.findings.iter().filter(|f| f.check == ID).map(|f| f.file.as_str()).collect();
    flagged.sort_unstable();
    assert_eq!(flagged, ["BRIEF.md", "docs/DRAFT-plan.md"]);
}

#[test]
fn the_hook_refuses_a_new_file_outside_the_homes() {
    let r = repo(Some(HOMES), &[]);
    let abs = r.0.join("BRIEF.md").display().to_string();
    let v = judge(&r.0, &abs);
    assert_eq!(v.code, 2);
    assert!(v.err.contains("not writing BRIEF.md") && v.err.contains("documents.homes"), "{v:?}");
    assert_eq!(code(&r.0, "salvaged/notes.md"), 2);
    // `..` is resolved before the homes are asked.
    assert_eq!(code(&r.0, "docs/arch/../../NOTE.md"), 2);
}

#[test]
fn the_hook_lets_a_home_a_generated_file_and_what_is_not_new_markdown_through() {
    let r = repo(Some(HOMES), &["OLD.md", "nested/.git/HEAD"]);
    for path in ["docs/arch/adr-2.md", "lib/README.md", "site/ref/x.md"] {
        assert_eq!(code(&r.0, &r.0.join(path).display().to_string()), 0, "{path}");
    }
    // Already there: the check's and the baseline's, not the hook's.
    assert_eq!(code(&r.0, "OLD.md"), 0);
    assert_eq!(code(&r.0, "notes.txt"), 0);
    // Not this repository's: outside it, a skipped directory, a nested repository.
    for path in ["../elsewhere.md", "/tmp/x/plan.md", "node_modules/p/CHANGES.md", "nested/PLAN.md"] {
        assert_eq!(code(&r.0, path), 0, "{path}");
    }
}

#[test]
fn without_homes_anything_goes_and_a_broken_config_goes_to_the_person() {
    assert_eq!(code(&repo(None, &[]).0, "BRIEF.md"), 0);
    assert_eq!(code(&repo(Some(r#"{"documents": {}}"#), &[]).0, "BRIEF.md"), 0);
    let broken = repo(Some(r#"{"documents": {"homes": {"file": []}}}"#), &[]);
    let v = judge(&broken.0, "BRIEF.md");
    assert_eq!(v.code, 1, "{v:?}");
}

#[test]
fn reads_the_path_claude_code_is_about_to_write() {
    let input = serde_json::json!({ "tool_name": "Write", "tool_input": { "file_path": "/w/a.md", "content": "x" } });
    assert_eq!(file_path(&input).as_deref(), Some("/w/a.md"));
    for none in [serde_json::json!({}), serde_json::json!({ "tool_input": { "file_path": "" } })] {
        assert_eq!(file_path(&none), None);
    }
}

#[test]
fn init_installs_the_write_hook_before_write() {
    let r = repo(None, &[]);
    assert_eq!(
        super::super::write_agent_hooks(&r.0, super::super::Agent::Claude, super::super::RUNNER, false).unwrap().code,
        0
    );
    let text = std::fs::read_to_string(r.0.join(".claude/settings.json")).unwrap();
    let s: serde_json::Value = serde_json::from_str(&text).unwrap();
    let pre = &s["hooks"]["PreToolUse"][0];
    assert_eq!(pre["matcher"], "Write");
    assert_eq!(pre["hooks"][0]["command"], "tidemark hook write");
}

// Claude Code on Windows names the file with backslashes, or with both (#45):
// the homes are matched against the forward-slash path all the same.
#[cfg(windows)]
#[test]
fn on_windows_backslashes_are_separators() {
    let r = repo(Some(HOMES), &[]);
    let abs = r.0.join(r"salvaged\notes.md").display().to_string();
    let v = judge(&r.0, &abs);
    assert_eq!(v.code, 2);
    assert!(v.err.contains("not writing salvaged/notes.md"), "{v:?}");
    assert_eq!(code(&r.0, r"docs\arch\..\..\NOTE.md"), 2);
    for path in [r"docs\arch\adr-3.md", r"lib/pkg\README.md", r"node_modules\p\CHANGES.md"] {
        assert_eq!(code(&r.0, path), 0, "{path}");
    }
}
