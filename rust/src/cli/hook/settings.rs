//! `init --agent-hooks`: Tidemark's hooks merged into `.claude/settings.json`,
//! every other hook and setting kept.
use std::path::Path;

use serde_json::{Value, json};

use crate::engine::Error;

const EDIT_MATCHER: &str = "Edit|MultiEdit|Write|NotebookEdit";
const WRITE_MATCHER: &str = "Write";
const EDIT_TIMEOUT: u32 = 60;
const WRITE_TIMEOUT: u32 = 10;
const STOP_TIMEOUT: u32 = 300;

/// The released binary, found on PATH: what the action installs and what a
/// developer puts there. Not an absolute path, which is one machine's.
pub(in crate::cli) const RUNNER: &str = "tidemark";

/// The entries that run `runner hook …`, by Claude Code event.
fn agent_hooks(runner: &str) -> [(&'static str, Value); 3] {
    let command = |kind: &str, timeout: u32| json!({ "type": "command", "command": format!("{runner} hook {kind}"), "timeout": timeout });
    [
        ("PreToolUse", json!({ "matcher": WRITE_MATCHER, "hooks": [command("write", WRITE_TIMEOUT)] })),
        ("PostToolUse", json!({ "matcher": EDIT_MATCHER, "hooks": [command("edit", EDIT_TIMEOUT)] })),
        ("Stop", json!({ "hooks": [command("stop", STOP_TIMEOUT)] })),
    ]
}

/// A command that runs Tidemark's own hook: `… tidemark … hook edit|stop|write`,
/// whichever way it is installed.
fn is_ours(command: &str) -> bool {
    let words: Vec<&str> = command.split_whitespace().collect();
    let Some(at) = words.iter().position(|w| w.rsplit('/').next().is_some_and(|name| name.contains("tidemark"))) else {
        return false;
    };
    let rest = words.get(at + 1..).unwrap_or_default();
    rest.windows(2).any(|w| matches!(w, ["hook", "edit" | "stop" | "write"]))
}

/// The Tidemark command a hook entry runs, if any.
fn ours_in(entry: &Value) -> Option<&str> {
    let hooks = entry.get("hooks")?.as_array()?;
    hooks.iter().filter_map(|h| h.get("command")?.as_str()).find(|c| is_ours(c))
}

/// What `init --agent-hooks` answers: the exit code, and what to print.
#[derive(Debug, PartialEq, Eq)]
pub(in crate::cli) struct Outcome {
    pub code: u8,
    pub out: String,
    pub err: String,
}

fn refuse(err: String) -> Outcome {
    Outcome { code: 2, out: String::new(), err }
}

/// The settings with Tidemark's hooks merged in; `Err` is why not. A
/// different Tidemark hook already there is replaced only with `force`.
fn merged(settings: &mut Value, runner: &str, force: bool) -> Result<bool, String> {
    let not_object = |what: &str| format!("tidemark: .claude/settings.json: {what} is not an object");
    let hooks = settings.as_object_mut().ok_or_else(|| not_object("the file"))?.entry("hooks").or_insert(json!({}));
    let hooks = hooks.as_object_mut().ok_or_else(|| not_object("\"hooks\""))?;
    let mut changed = false;
    for (event, entry) in agent_hooks(runner) {
        let list = hooks.entry(event).or_insert(json!([]));
        let list = list
            .as_array_mut()
            .ok_or_else(|| format!("tidemark: .claude/settings.json: hooks.{event} is not a list"))?;
        let want = ours_in(&entry).map(str::to_owned);
        let Some(at) = list.iter().position(|e| ours_in(e).is_some()) else {
            list.push(entry);
            changed = true;
            continue;
        };
        let have = list.get(at).and_then(ours_in).map(str::to_owned);
        if have == want {
            continue;
        }
        if !force {
            return Err(format!(
                "tidemark: .claude/settings.json already runs \"{}\" on {event} — edit it, or run init --agent-hooks --force",
                have.unwrap_or_default()
            ));
        }
        if let Some(slot) = list.get_mut(at) {
            *slot = entry;
        }
        changed = true;
    }
    Ok(changed)
}

/// Merge Tidemark's hooks into `root/.claude/settings.json`.
pub(in crate::cli) fn write_agent_hooks(root: &Path, runner: &str, force: bool) -> Result<Outcome, Error> {
    let dir = root.join(".claude");
    let path = dir.join("settings.json");
    let io = |e: std::io::Error| Error::Io(format!("{}: {e}", path.display()));
    let mut settings = match std::fs::read_to_string(&path) {
        Ok(text) => match serde_json::from_str::<Value>(&text) {
            Ok(v) => v,
            Err(e) => return Ok(refuse(format!("tidemark: .claude/settings.json: {e}"))),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => json!({}),
        Err(e) => return Err(io(e)),
    };
    match merged(&mut settings, runner, force) {
        Err(err) => Ok(refuse(err)),
        Ok(false) => Ok(Outcome {
            code: 0,
            out: "tidemark: .claude/settings.json already has Tidemark's hooks".to_owned(),
            err: String::new(),
        }),
        Ok(true) => {
            std::fs::create_dir_all(&dir).map_err(io)?;
            let text = serde_json::to_string_pretty(&settings).map_err(|e| Error::Io(e.to_string()))? + "\n";
            std::fs::write(&path, text).map_err(io)?;
            let out = format!(
                "tidemark: wrote Tidemark's hooks into .claude/settings.json ({runner} hook write, hook edit, hook stop)"
            );
            Ok(Outcome { code: 0, out, err: String::new() })
        }
    }
}
