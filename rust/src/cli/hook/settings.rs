//! `init --agent-hooks`: Tidemark's hooks merged into each agent's settings
//! (`agent.rs` says where), every other hook and setting kept.
use std::path::Path;

use serde_json::{Value, json};

use crate::engine::Error;

use super::agent::Agent;

/// The released binary, found on PATH: what the action installs and what a
/// developer puts there. Not an absolute path, which is one machine's.
pub(in crate::cli) const RUNNER: &str = "tidemark";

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

/// The Tidemark command a hook entry runs, if any: nested under `hooks`, or
/// the entry's own `command` (Copilot's entries are flat).
fn ours_in(entry: &Value) -> Option<&str> {
    let own = entry.get("command").and_then(Value::as_str).into_iter();
    let nested = entry.get("hooks").and_then(Value::as_array).into_iter().flatten();
    own.chain(nested.filter_map(|h| h.get("command")?.as_str())).find(|c| is_ours(c))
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
fn merged(settings: &mut Value, agent: Agent, runner: &str, force: bool) -> Result<bool, String> {
    let file = agent.file();
    let not_object = |what: &str| format!("tidemark: {file}: {what} is not an object");
    let hooks = settings.as_object_mut().ok_or_else(|| not_object("the file"))?.entry("hooks").or_insert(json!({}));
    let hooks = hooks.as_object_mut().ok_or_else(|| not_object("\"hooks\""))?;
    let mut changed = false;
    for (event, entry) in agent.hooks(runner) {
        let list = hooks.entry(event).or_insert(json!([]));
        let list = list.as_array_mut().ok_or_else(|| format!("tidemark: {file}: hooks.{event} is not a list"))?;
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
                "tidemark: {file} already runs \"{}\" on {event} — edit it, or run init --agent-hooks --force",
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

/// The settings file as it is, the agent's empty one if there is none, or
/// why it cannot be merged into.
fn read_settings(path: &Path, agent: Agent) -> Result<Result<Value, Outcome>, Error> {
    match std::fs::read_to_string(path) {
        Ok(text) => {
            Ok(serde_json::from_str::<Value>(&text).map_err(|e| refuse(format!("tidemark: {}: {e}", agent.file()))))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Ok(agent.empty())),
        Err(e) => Err(Error::Io(format!("{}: {e}", path.display()))),
    }
}

/// Merge Tidemark's hooks into the agent's settings file under `root`.
pub(in crate::cli) fn write_agent_hooks(
    root: &Path,
    agent: Agent,
    runner: &str,
    force: bool,
) -> Result<Outcome, Error> {
    let file = agent.file();
    let path = root.join(file);
    let mut settings = match read_settings(&path, agent)? {
        Ok(v) => v,
        Err(refused) => return Ok(refused),
    };
    match merged(&mut settings, agent, runner, force) {
        Err(err) => Ok(refuse(err)),
        Ok(false) => {
            Ok(Outcome { code: 0, out: format!("tidemark: {file} already has Tidemark's hooks"), err: String::new() })
        }
        Ok(true) => {
            let io = |e: std::io::Error| Error::Io(format!("{}: {e}", path.display()));
            std::fs::create_dir_all(path.parent().unwrap_or(root)).map_err(io)?;
            let text = serde_json::to_string_pretty(&settings).map_err(|e| Error::Io(e.to_string()))? + "\n";
            std::fs::write(&path, text).map_err(io)?;
            let which = if agent.hooks(runner).len() == 3 {
                "hook write, hook edit, hook stop"
            } else {
                "hook edit, hook stop"
            };
            let out = format!("tidemark: wrote Tidemark's hooks into {file} ({runner} {which})");
            Ok(Outcome { code: 0, out, err: String::new() })
        }
    }
}
