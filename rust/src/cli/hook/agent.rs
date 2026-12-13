//! The agents whose hooks Tidemark answers (#44): where each reads its hooks,
//! what it says on stdin, and how a hook hands findings back to it. Each
//! format is as its maker documents it, read before it was written here:
//!
//! - Claude Code: `.claude/settings.json`; exit 2 shows stderr to the agent.
//! - Gemini CLI: `.gemini/settings.json`, timeouts in milliseconds; exit 2 on
//!   `AfterTool` puts stderr in place of the tool's result, on `BeforeTool`
//!   refuses the call, on `AfterAgent` starts another turn with stderr.
//! - Codex: `.codex/hooks.json`; exit 2 on `PostToolUse` and `Stop` sends the
//!   reason on stderr; `Stop` takes only JSON on stdout, so stdout stays empty.
//! - GitHub Copilot (cloud agent, CLI, VS Code): `.github/hooks/*.json`,
//!   `version: 1`, flat entries with `timeoutSec`. Exit 2 is only a warning
//!   there, so findings go on stdout as JSON: `additionalContext` after a
//!   tool, `decision: "block"` with a `reason` at `agentStop`.
//!
//! Codex's edits arrive as a patch and Copilot's tool arguments are not
//! documented, so neither gets `hook write`: it needs the file's path.
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::cli) enum Agent {
    Claude,
    Gemini,
    Codex,
    Copilot,
}

/// The names `--agent` takes, in the order the help lists them.
pub(in crate::cli) const NAMES: &str = "claude, gemini, codex, copilot";

impl Agent {
    pub(in crate::cli) fn named(name: &str) -> Option<Agent> {
        Some(match name {
            "claude" => Agent::Claude,
            "gemini" => Agent::Gemini,
            "codex" => Agent::Codex,
            "copilot" => Agent::Copilot,
            _ => return None,
        })
    }

    pub(in crate::cli) fn name(self) -> &'static str {
        match self {
            Agent::Claude => "claude",
            Agent::Gemini => "gemini",
            Agent::Codex => "codex",
            Agent::Copilot => "copilot",
        }
    }

    /// The settings file, from the repository's root.
    pub(super) fn file(self) -> &'static str {
        match self {
            Agent::Claude => ".claude/settings.json",
            Agent::Gemini => ".gemini/settings.json",
            Agent::Codex => ".codex/hooks.json",
            Agent::Copilot => ".github/hooks/tidemark.json",
        }
    }

    /// The variable the agent sets to the project's root, if it sets one.
    pub(super) fn root_var(self) -> Option<&'static str> {
        match self {
            Agent::Claude => Some("CLAUDE_PROJECT_DIR"),
            Agent::Gemini => Some("GEMINI_PROJECT_DIR"),
            Agent::Codex | Agent::Copilot => None,
        }
    }

    /// The command a hook runs: Claude Code's stays as it was before #44.
    fn command(self, runner: &str, kind: &str) -> String {
        match self {
            Agent::Claude => format!("{runner} hook {kind}"),
            _ => format!("{runner} hook {kind} --agent {}", self.name()),
        }
    }

    /// One entry of the hooks list: `seconds` in the agent's own unit and key.
    fn entry(self, runner: &str, kind: &str, matcher: Option<&str>, seconds: u32) -> Value {
        let command = self.command(runner, kind);
        let mut entry = match self {
            Agent::Claude | Agent::Codex => {
                json!({ "hooks": [{ "type": "command", "command": command, "timeout": seconds }] })
            }
            Agent::Gemini => {
                json!({ "hooks": [{ "type": "command", "command": command, "timeout": seconds * 1000 }] })
            }
            Agent::Copilot => json!({ "type": "command", "command": command, "timeoutSec": seconds }),
        };
        if let (Some(m), Some(obj)) = (matcher, entry.as_object_mut()) {
            obj.insert("matcher".to_owned(), json!(m));
        }
        entry
    }

    /// The entries `init --agent-hooks` writes, by the agent's event name.
    pub(super) fn hooks(self, runner: &str) -> Vec<(&'static str, Value)> {
        let (write, edit, stop) = (10, 60, 300);
        match self {
            Agent::Claude => vec![
                ("PreToolUse", self.entry(runner, "write", Some("Write"), write)),
                ("PostToolUse", self.entry(runner, "edit", Some("Edit|MultiEdit|Write|NotebookEdit"), edit)),
                ("Stop", self.entry(runner, "stop", None, stop)),
            ],
            Agent::Gemini => vec![
                ("BeforeTool", self.entry(runner, "write", Some("write_file"), write)),
                ("AfterTool", self.entry(runner, "edit", Some("write_file|replace"), edit)),
                ("AfterAgent", self.entry(runner, "stop", None, stop)),
            ],
            Agent::Codex => vec![
                ("PostToolUse", self.entry(runner, "edit", Some("apply_patch"), edit)),
                ("Stop", self.entry(runner, "stop", None, stop)),
            ],
            Agent::Copilot => vec![
                ("postToolUse", self.entry(runner, "edit", Some("edit|create"), edit)),
                ("agentStop", self.entry(runner, "stop", None, stop)),
            ],
        }
    }

    /// What the file holds besides the hooks when Tidemark creates it.
    pub(super) fn empty(self) -> Value {
        match self {
            Agent::Copilot => json!({ "version": 1, "hooks": {} }),
            _ => json!({}),
        }
    }

    /// How the hook answers: `code` is Claude Code's (0 clean, 2 findings for
    /// the agent, 1 Tidemark not running), `report` what the runs said.
    pub(super) fn answer(self, kind: &str, code: u8, report: &str) -> Reply {
        let mut reply = Reply { code, out: String::new(), err: report.to_owned() };
        match (self, code) {
            (Agent::Copilot, 0) => reply.out = "{}\n".to_owned(),
            (Agent::Copilot, 2) => {
                let answer = if kind == "stop" {
                    json!({ "decision": "block", "reason": report })
                } else {
                    json!({ "additionalContext": report })
                };
                reply = Reply { code: 0, out: format!("{answer}\n"), err: String::new() };
            }
            // Their edit hook's stderr stands in for the tool's own result:
            // say the edit was made, so the agent does not make it again.
            (Agent::Gemini | Agent::Codex, 2) if kind == "edit" => {
                reply.err = format!("The edit was made. Tidemark finds it above the mark:\n{report}");
            }
            _ => {}
        }
        reply
    }
}

/// A hook's exit code and what it writes to stdout and stderr.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Reply {
    pub code: u8,
    pub out: String,
    pub err: String,
}
