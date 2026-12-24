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
    let r = write_agent_hooks(&d.0, Agent::Claude, RUNNER, false).unwrap();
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
    let again = write_agent_hooks(&d.0, Agent::Claude, RUNNER, false).unwrap();
    assert_eq!(again.out, "tidemark: .claude/settings.json already has Tidemark's hooks");
    assert_eq!(std::fs::read_to_string(d.0.join(".claude/settings.json")).unwrap(), before);
}

#[test]
fn a_different_tidemark_hook_is_replaced_only_with_force_another_tool_is_never() {
    let d = dir(Some(
        r#"{"hooks": {"PostToolUse": [{"matcher": "Write", "hooks": [{"type": "command", "command": "npx --yes github:o/tidemark#v0.5.0 hook edit"}]}, {"hooks": [{"type": "command", "command": "mytool hook edit"}]}]}}"#,
    ));
    let refused = write_agent_hooks(&d.0, Agent::Claude, RUNNER, false).unwrap();
    assert_eq!(refused.code, 2);
    assert!(
        refused.err.contains("already runs \"npx --yes github:o/tidemark#v0.5.0 hook edit\" on PostToolUse"),
        "{refused:?}"
    );
    assert!(settings_of(&d)["hooks"].get("Stop").is_none(), "a refusal writes nothing");
    assert_eq!(write_agent_hooks(&d.0, Agent::Claude, RUNNER, true).unwrap().code, 0);
    let s = settings_of(&d);
    assert_eq!(s["hooks"]["PostToolUse"][0]["hooks"][0]["command"], "tidemark hook edit");
    assert_eq!(s["hooks"]["PostToolUse"][1]["hooks"][0]["command"], "mytool hook edit");
}

#[test]
fn creates_the_file_and_refuses_one_it_cannot_read() {
    let d = dir(None);
    assert_eq!(write_agent_hooks(&d.0, Agent::Claude, RUNNER, false).unwrap().code, 0);
    assert_eq!(settings_of(&d)["hooks"]["Stop"][0]["hooks"][0]["timeout"], 300);
    let bad = dir(Some("{ not json"));
    let r = write_agent_hooks(&bad.0, Agent::Claude, RUNNER, false).unwrap();
    assert_eq!((r.code, r.err.starts_with("tidemark: .claude/settings.json: ")), (2, true), "{r:?}");
    let list = dir(Some("[]"));
    let r: Outcome = write_agent_hooks(&list.0, Agent::Claude, RUNNER, false).unwrap();
    assert_eq!(r.code, 2);
}

fn read(d: &Dir, file: &str) -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(d.0.join(file)).unwrap()).unwrap()
}

#[test]
fn each_agent_gets_its_hooks_where_it_reads_them_in_its_own_shape() {
    let d = dir(None);
    for agent in [Agent::Gemini, Agent::Codex, Agent::Copilot] {
        assert_eq!(write_agent_hooks(&d.0, agent, RUNNER, false).unwrap().code, 0, "{agent:?}");
    }
    let gemini = read(&d, ".gemini/settings.json");
    assert_eq!(gemini["hooks"]["BeforeTool"][0]["matcher"], "write_file");
    assert_eq!(gemini["hooks"]["AfterTool"][0]["matcher"], "write_file|replace");
    assert_eq!(
        gemini["hooks"]["AfterAgent"][0]["hooks"][0],
        serde_json::json!({ "type": "command", "command": "tidemark hook stop --agent gemini", "timeout": 300_000 })
    );
    let codex = read(&d, ".codex/hooks.json");
    assert_eq!(codex["hooks"]["PostToolUse"][0]["matcher"], "apply_patch");
    assert_eq!(codex["hooks"]["Stop"][0]["hooks"][0]["timeout"], 300);
    assert!(codex["hooks"].get("PreToolUse").is_none(), "no write hook: a patch names no file_path");
    let copilot = read(&d, ".github/hooks/tidemark.json");
    assert_eq!(copilot["version"], 1);
    assert_eq!(
        copilot["hooks"]["postToolUse"][0],
        serde_json::json!({ "type": "command", "command": "tidemark hook edit --agent copilot", "timeoutSec": 60, "matcher": "edit|create" })
    );
    assert_eq!(copilot["hooks"]["agentStop"][0]["command"], "tidemark hook stop --agent copilot");
    let again = write_agent_hooks(&d.0, Agent::Copilot, RUNNER, false).unwrap();
    assert_eq!(again.out, "tidemark: .github/hooks/tidemark.json already has Tidemark's hooks");
}

#[test]
fn another_agents_file_keeps_its_hooks_and_a_broken_one_is_refused() {
    let d = dir(None);
    std::fs::create_dir_all(d.0.join(".gemini")).unwrap();
    std::fs::write(
        d.0.join(".gemini/settings.json"),
        r#"{"theme": "x", "hooks": {"AfterTool": [{"matcher": "*", "hooks": [{"type": "command", "command": "log.sh"}]}]}}"#,
    )
    .unwrap();
    assert_eq!(write_agent_hooks(&d.0, Agent::Gemini, RUNNER, false).unwrap().code, 0);
    let s = read(&d, ".gemini/settings.json");
    assert_eq!(
        (s["theme"].as_str(), s["hooks"]["AfterTool"][0]["hooks"][0]["command"].as_str()),
        (Some("x"), Some("log.sh"))
    );
    std::fs::create_dir_all(d.0.join(".codex")).unwrap();
    std::fs::write(d.0.join(".codex/hooks.json"), r#"{"hooks": {"Stop": {}}}"#).unwrap();
    let r = write_agent_hooks(&d.0, Agent::Codex, RUNNER, false).unwrap();
    assert_eq!((r.code, r.err.as_str()), (2, "tidemark: .codex/hooks.json: hooks.Stop is not a list"));
}

#[test]
fn reads_the_agent_after_the_kind_and_refuses_anything_else() {
    let args = |w: &[&str]| w.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    assert_eq!(parse_hook_args(&args(&["edit"])), Ok(("edit", Agent::Claude)));
    assert_eq!(parse_hook_args(&args(&["stop", "--agent", "copilot"])), Ok(("stop", Agent::Copilot)));
    assert!(parse_hook_args(&args(&["stop", "--agent", "cursor"])).unwrap_err().contains("unknown agent \"cursor\""));
    for bad in [&[][..], &["lint"], &["edit", "--agent"], &["edit", "gemini"]] {
        assert!(parse_hook_args(&args(bad)).is_err(), "{bad:?}");
    }
}

const REPORT: &str = "tidemark: 1 new finding\n  size/function f in a.rs\n";

#[test]
fn claude_and_gemini_and_codex_hand_findings_back_on_stderr_with_exit_2() {
    let claude = Agent::Claude.answer("edit", 2, REPORT);
    assert_eq!(claude, agent::Reply { code: 2, out: String::new(), err: REPORT.to_owned() });
    for a in [Agent::Gemini, Agent::Codex] {
        let edit = a.answer("edit", 2, REPORT);
        assert_eq!((edit.code, edit.out.as_str()), (2, ""), "{a:?}");
        assert!(edit.err.starts_with("The edit was made.") && edit.err.ends_with(REPORT), "{edit:?}");
        assert_eq!(a.answer("stop", 2, REPORT).err, REPORT);
        assert_eq!(a.answer("stop", 0, ""), agent::Reply { code: 0, out: String::new(), err: String::new() });
    }
}

#[test]
fn copilot_hears_findings_as_json_on_stdout_because_its_exit_2_is_a_warning() {
    let edit = Agent::Copilot.answer("edit", 2, REPORT);
    assert_eq!((edit.code, edit.err.as_str()), (0, ""));
    let v: serde_json::Value = serde_json::from_str(&edit.out).unwrap();
    assert_eq!(v, serde_json::json!({ "additionalContext": REPORT }));
    let stop: serde_json::Value = serde_json::from_str(&Agent::Copilot.answer("stop", 2, REPORT).out).unwrap();
    assert_eq!(stop, serde_json::json!({ "decision": "block", "reason": REPORT }));
    assert_eq!(Agent::Copilot.answer("stop", 0, "").out, "{}\n");
    let broken = Agent::Copilot.answer("stop", 1, "tidemark: .tidemark/config.json: x\n");
    assert_eq!((broken.code, broken.out.as_str()), (1, ""), "Tidemark not running is the person's, not the agent's");
}

#[test]
fn a_second_stop_is_let_through_for_every_agent() {
    let runs = || vec![(2, REPORT.to_owned()), (0, String::new())];
    assert_eq!(verdict("stop", runs(), false), (2, REPORT.to_owned()));
    let (code, report) = verdict("stop", runs(), true);
    assert!(code == 0 && report.contains("left for the person"), "{report}");
    assert_eq!(verdict("edit", runs(), true).0, 2, "only a stop is let through");
    assert_eq!(Agent::Copilot.answer("stop", code, &report).out, "{}\n");
}

#[test]
fn the_root_is_the_agents_cwd_or_the_nearest_tidemark_above_it() {
    let d = dir(None);
    std::fs::create_dir_all(d.0.join(".tidemark")).unwrap();
    std::fs::create_dir_all(d.0.join("sub/deep")).unwrap();
    let deep = d.0.join("sub/deep").display().to_string();
    assert_eq!(root_of(Agent::Codex, Some(deep), Path::new("/elsewhere")), d.0);
    assert_eq!(root_of(Agent::Copilot, None, Path::new("/elsewhere")), PathBuf::from("/elsewhere"));
}

#[test]
fn every_agents_malformed_input_is_no_input() {
    // Copilot's agentStop is camelCase but names `stop_hook_active` as the others do.
    let copilot = r#"{"sessionId": "s", "cwd": "/w", "stopReason": "end_turn", "stop_hook_active": true}"#;
    assert_eq!(parse_input(copilot), Input { stop_hook_active: true, cwd: Some("/w".to_owned()) });
    for none in ["{", "null", "42", r#"{"cwd": 3, "stop_hook_active": null}"#] {
        assert_eq!(parse_input(none), Input::default(), "{none:?}");
    }
}

#[test]
fn a_mistyped_event_or_option_names_the_nearest() {
    let args = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    assert!(parse_hook_args(&args(&["edti"])).unwrap_err().ends_with("; did you mean edit?"));
    assert!(!parse_hook_args(&args(&["bogus"])).unwrap_err().contains("did you mean"));
    assert!(parse_hook_args(&args(&["edit", "--agnet", "codex"])).unwrap_err().contains("did you mean --agent?"));
}
