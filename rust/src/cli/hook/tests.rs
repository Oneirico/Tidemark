use std::path::PathBuf;

use super::settings::{Outcome, write_agent_hooks};
use super::*;

#[test]
fn reads_claude_codes_input_and_takes_anything_else_as_none() {
    assert_eq!(
        parse_input(r#"{"stop_hook_active": true, "cwd": "/w", "hook_event_name": "Stop"}"#),
        Input { stop_hook_active: true, cwd: Some("/w".to_owned()) }
    );
    for none in ["", "not json", "[]", r#"{"stop_hook_active": "yes", "cwd": ""}"#] {
        assert_eq!(parse_input(none), Input::default(), "{none:?}");
    }
}

#[test]
fn findings_go_to_the_agent_and_a_tidemark_that_cannot_run_to_the_person() {
    assert_eq!((to_hook(0), to_hook(1), to_hook(2), to_hook(9)), (0, 2, 1, 1));
}

#[test]
fn edit_checks_the_changed_files_and_stop_the_whole_and_the_base_when_set() {
    assert_eq!(plan("edit", Some("abc")), [["check", "--changed"]]);
    assert_eq!(plan("stop", None), [vec!["check"]]);
    assert_eq!(plan("stop", Some("abc")), [vec!["check"], vec!["check", "--base", "abc"]]);
}

struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn dir(settings: Option<&str>) -> Dir {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let root = std::env::temp_dir().join(format!("tidemark-hooks-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join(".claude")).unwrap();
    if let Some(s) = settings {
        std::fs::write(root.join(".claude/settings.json"), s).unwrap();
    }
    Dir(root)
}

fn settings_of(d: &Dir) -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(d.0.join(".claude/settings.json")).unwrap()).unwrap()
}

#[test]
fn writes_both_hooks_keeps_every_other_and_is_idempotent() {
    let d = dir(Some(
        r#"{"permissions": {"allow": ["Bash(cargo test)"]}, "hooks": {"PostToolUse": [{"matcher": "Bash", "hooks": [{"type": "command", "command": "echo hi"}]}]}}"#,
    ));
    let r = write_agent_hooks(&d.0, RUNNER, false).unwrap();
    assert_eq!(r.code, 0, "{r:?}");
    let s = settings_of(&d);
    assert_eq!(s["permissions"], serde_json::json!({ "allow": ["Bash(cargo test)"] }));
    assert_eq!(s["hooks"]["PostToolUse"][0]["hooks"][0]["command"], "echo hi");
    let edit = &s["hooks"]["PostToolUse"][1];
    assert_eq!(edit["matcher"], "Edit|MultiEdit|Write|NotebookEdit");
    assert_eq!(
        edit["hooks"][0],
        serde_json::json!({ "type": "command", "command": "tidemark hook edit", "timeout": 60 })
    );
    assert_eq!(s["hooks"]["Stop"][0]["hooks"][0]["command"], "tidemark hook stop");
    let before = std::fs::read_to_string(d.0.join(".claude/settings.json")).unwrap();
    let again = write_agent_hooks(&d.0, RUNNER, false).unwrap();
    assert_eq!(again.out, "tidemark: .claude/settings.json already has Tidemark's hooks");
    assert_eq!(std::fs::read_to_string(d.0.join(".claude/settings.json")).unwrap(), before);
}

#[test]
fn a_different_tidemark_hook_is_replaced_only_with_force_another_tool_is_never() {
    let d = dir(Some(
        r#"{"hooks": {"PostToolUse": [{"matcher": "Write", "hooks": [{"type": "command", "command": "npx --yes github:o/tidemark#v0.5.0 hook edit"}]}, {"hooks": [{"type": "command", "command": "mytool hook edit"}]}]}}"#,
    ));
    let refused = write_agent_hooks(&d.0, RUNNER, false).unwrap();
    assert_eq!(refused.code, 2);
    assert!(
        refused.err.contains("already runs \"npx --yes github:o/tidemark#v0.5.0 hook edit\" on PostToolUse"),
        "{refused:?}"
    );
    assert!(settings_of(&d)["hooks"].get("Stop").is_none(), "a refusal writes nothing");
    assert_eq!(write_agent_hooks(&d.0, RUNNER, true).unwrap().code, 0);
    let s = settings_of(&d);
    assert_eq!(s["hooks"]["PostToolUse"][0]["hooks"][0]["command"], "tidemark hook edit");
    assert_eq!(s["hooks"]["PostToolUse"][1]["hooks"][0]["command"], "mytool hook edit");
}

#[test]
fn creates_the_file_and_refuses_one_it_cannot_read() {
    let d = dir(None);
    assert_eq!(write_agent_hooks(&d.0, RUNNER, false).unwrap().code, 0);
    assert_eq!(settings_of(&d)["hooks"]["Stop"][0]["hooks"][0]["timeout"], 300);
    let bad = dir(Some("{ not json"));
    let r = write_agent_hooks(&bad.0, RUNNER, false).unwrap();
    assert_eq!((r.code, r.err.starts_with("tidemark: .claude/settings.json: ")), (2, true), "{r:?}");
    let list = dir(Some("[]"));
    let r: Outcome = write_agent_hooks(&list.0, RUNNER, false).unwrap();
    assert_eq!(r.code, 2);
}
