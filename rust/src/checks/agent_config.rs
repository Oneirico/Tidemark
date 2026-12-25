//! `agent-config` (#36): the settings an agent trusts, read as committed. A
//! hook or an MCP server runs a command on every machine that opens the
//! repository; a permission list decides what an agent may do unasked.
//!
//! - `pipe-to-shell`: a command that pipes a download into a shell or an
//!   interpreter (`curl … | sh`, `bash <(wget …)`): what runs is whatever the
//!   server says today;
//! - `missing-script`: a command that runs a script by a path the tree does not
//!   have — the hook fails, or runs what someone puts there later;
//! - `allow-all`: a permission that allows every shell command (`Bash`,
//!   `Bash(*)`, `*`) or a committed bypass mode;
//! - `unpinned-server`: an MCP server launched from a registry package with no
//!   version (`npx some-server`, `uvx some-server`): each start may fetch new code.
//!
//! The same rules read the files agents load as instructions (#83, the list
//! `doc-claims` and `hidden-unicode` read): a skill's, sub-agent's or
//! command's `allowed-tools`/`tools` front matter (`allow-all`), the shell
//! blocks of a `SKILL.md`, and the scripts a skill bundles (`pipe-to-shell`,
//! `missing-script`). A shell command there may run over several lines (`shell.rs`).
//!
//! Static: nothing is fetched or run. Keys name what was found, never where.
use serde_json::{Map, Value};

use super::context::Ctx;
use super::fields::{Problems, list};
use super::finding::{Finding, Severity};
use super::instructions;
use super::{Check, Output};

mod data;
mod read;
mod rules;
mod shell;
mod skills;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_hooks;
#[cfg(test)]
mod tests_lines;
#[cfg(test)]
mod tests_skills;
#[cfg(test)]
mod tests_wrapped;

use read::Item;
use shell::Command;

pub struct AgentConfig;

const ID: &str = "agent-config";
const FILES: &str = "files";
const INSTRUCTIONS: &str = "instructionFiles";

impl Check for AgentConfig {
    fn id(&self) -> &'static str {
        ID
    }
    fn title(&self) -> &'static str {
        "Agent configuration runs nothing unpinned or unseen"
    }
    fn description(&self) -> &'static str {
        "Hooks, MCP servers, skills and their scripts that pipe a download into a shell, run a missing script or an unpinned package; permissions and skill or sub-agent tools that allow every command."
    }
    fn reads(&self) -> super::Reads {
        super::Reads::NoSource
    }
    fn per_file(&self) -> bool {
        false
    }
    fn validate(&self, settings: &Map<String, Value>) -> Result<(), String> {
        let mut problems = Problems::default();
        problems.unknown(settings, &[FILES, INSTRUCTIONS], "");
        problems.strings(settings, FILES, "");
        problems.strings(settings, INSTRUCTIONS, "");
        problems.into_result(())
    }
    fn settings(&self) -> Value {
        serde_json::json!({
            FILES: list("Globs of the agent settings files to read. Replaces the default list (`.claude/settings.json`, `.mcp.json`, `.cursor/mcp.json`, `.vscode/mcp.json`, `.gemini/settings.json`, `.codex/hooks.json`, `**/hooks/hooks.json`)."),
            INSTRUCTIONS: list("Globs of the files agents load as instructions, whose front matter, shell blocks and bundled scripts are read. Replaces the default list, the one doc-claims and hidden-unicode read (AGENTS.md, CLAUDE.md, .claude/skills/**, .claude/agents, .claude/commands, …)."),
        })
    }
    fn run(&self, ctx: &Ctx, settings: &Map<String, Value>) -> Vec<Output> {
        let exists = |rel: &str| ctx.present(rel);
        // Read whatever `exclude` says: a repository excludes `.claude/**` from
        // the code checks, not from what its agents are allowed to run.
        let configs = ctx.read_tree(&instructions::globs(settings, FILES, &instructions::SETTINGS));
        let taught = ctx.read_tree(&instructions::globs(settings, INSTRUCTIONS, &instructions::FILES));
        let skills = skills::skill_dirs(taught.iter().map(|(rel, _)| rel.as_str()));
        let placed =
            |rel: &str, text: &str| skills::items(rel, text, &skills).into_iter().map(|(row, i)| (Some(row), i));
        let read = configs.into_iter().map(|(rel, text)| {
            let items: Vec<_> = read::items(&rel, &text).into_iter().map(|item| (None, item)).collect();
            (items, rel, text)
        });
        let taught = taught.into_iter().map(|(rel, text)| (placed(&rel, &text).collect(), rel, text));
        let mut out = Vec::new();
        for (items, rel, text) in read.chain(taught) {
            let hits = items.iter().flat_map(|(row, item)| judge(item, &exists).into_iter().map(|h| (*row, h)));
            let mut found: Vec<Finding> = hits.map(|(row, h)| finding(&rel, &text, row, h)).collect();
            // JSON objects are read in key order: the file's order reads better.
            found.sort_by_key(|f| f.line);
            out.extend(found);
        }
        out.into_iter().map(Output::Finding).collect()
    }
}

/// One thing found: its kind, what it is (the key's body), the text to find
/// its line by, and the message.
pub(super) struct Hit {
    kind: &'static str,
    what: String,
    near: String,
    message: String,
    /// The line, when it is known and not to be looked for.
    line: Option<u32>,
}

fn judge(item: &Item, exists: &dyn Fn(&str) -> bool) -> Vec<Hit> {
    match item {
        Item::Command { text, cwd } => command(text, cwd.as_deref(), exists),
        Item::Plugin { text, roots } => {
            let scripts = rules::plugin_scripts(text, roots).into_iter();
            let absent = scripts.filter(|(_, paths)| !paths.iter().any(|p| exists(p)));
            let absent = absent.filter_map(|(written, paths)| Some(not_there(written, paths.into_iter().next()?)));
            piped(text).into_iter().chain(absent).collect()
        }
        // What a script runs by path is the script's business: only a download is judged.
        Item::Bundled(line) => piped(line).into_iter().collect(),
        Item::Skill { text, dir } => piped(text).into_iter().chain(skill_scripts(text, dir, exists)).collect(),
        Item::Wrapped { command, first, dir } => {
            let line = |row: usize| first.saturating_add(u32::try_from(row).unwrap_or(u32::MAX));
            let pipes = rules::wrapped_pipes(command).into_iter();
            let mut hits: Vec<Hit> = pipes.map(|(row, p)| Hit { line: Some(line(row)), ..downloaded(p) }).collect();
            hits.extend(dir.iter().flat_map(|dir| wrapped_scripts(command, dir, exists)));
            hits
        }
        Item::Server { name, words, cwd } => {
            let mut hits = command(&words.join(" "), cwd.as_deref(), exists);
            hits.extend(rules::unpinned(words).map(|package| Hit {
                kind: "unpinned-server",
                message: format!(
                    "MCP server `{name}` runs `{package}` with no version: each start may fetch new code; pin it (`{package}@1.2.3`, `{package}==1.2.3`)."
                ),
                near: package.clone(),
                what: package,
                line: None,
            }));
            hits
        }
        Item::Allow(entry) => rules::allows_all(entry)
            .then(|| Hit {
                kind: "allow-all",
                what: entry.clone(),
                near: entry.clone(),
                line: None,
                message: format!("`{entry}` allows every shell command: name the commands meant (`Bash(npm test)`)."),
            })
            .into_iter()
            .collect(),
        Item::Mode(mode) => (mode == "bypassPermissions")
            .then(|| Hit {
                kind: "allow-all",
                what: mode.clone(),
                near: mode.clone(),
                line: None,
                message: format!("`defaultMode: {mode}` in a committed file lets every agent here act unasked: leave the mode to each developer."),
            })
            .into_iter()
            .collect(),
    }
}

/// The scripts a skill's command runs that are neither in its folder nor at the root.
fn skill_scripts(text: &str, dir: &str, exists: &dyn Fn(&str) -> bool) -> Vec<Hit> {
    let at_root = missing(text, None, exists);
    let mut hits = missing(text, Some(dir), exists);
    hits.retain(|h| at_root.iter().any(|r| r.near == h.near));
    hits
}

/// The same of a command over several lines. `uv run \`, then `python x.py`: a
/// line that opens with an interpreter runs its script whatever came before;
/// one that opens with a path is an argument, unless only variables and
/// wrappers stand before it.
fn wrapped_scripts(command: &Command, dir: &str, exists: &dyn Fn(&str) -> bool) -> Vec<Hit> {
    let mut hits = skill_scripts(&command.text, dir, exists);
    let mut before = String::new();
    for line in command.lines(0..command.text.len()) {
        let runs = rules::awaits_program(&before);
        let more = skill_scripts(line, dir, exists).into_iter();
        let more: Vec<Hit> = more
            .filter(|h| runs || !line.trim_start().starts_with(&h.near))
            .filter(|h| hits.iter().all(|known| known.near != h.near))
            .collect();
        hits.extend(more);
        before.push_str(line);
    }
    hits
}

fn piped(text: &str) -> Option<Hit> {
    rules::pipes_to_shell(text).map(downloaded)
}

fn downloaded(pipe: String) -> Hit {
    Hit {
        kind: "pipe-to-shell",
        message: format!(
            "`{pipe}` runs whatever the server sends today, on every machine that loads this: download a pinned file and check its hash, or vendor it."
        ),
        near: pipe.split_whitespace().next().unwrap_or_default().to_owned(),
        what: pipe,
        line: None,
    }
}

fn command(text: &str, cwd: Option<&str>, exists: &dyn Fn(&str) -> bool) -> Vec<Hit> {
    piped(text).into_iter().chain(missing(text, cwd, exists)).collect()
}

fn missing(text: &str, cwd: Option<&str>, exists: &dyn Fn(&str) -> bool) -> Vec<Hit> {
    let mut hits = Vec::new();
    for (written, path) in rules::scripts(text, cwd) {
        if !exists(&path) {
            hits.push(not_there(written, path));
        }
    }
    hits
}

fn not_there(written: String, path: String) -> Hit {
    Hit {
        kind: "missing-script",
        message: format!("`{written}` is not in the tree: the command fails, or runs what is put there later."),
        near: written,
        what: path,
        line: None,
    }
}

/// `from`: the 0-based row what was judged starts on. A settings file is read as
/// JSON, which keeps none: there the line with all of what was found is
/// preferred to the first that only names it.
fn finding(rel: &str, text: &str, from: Option<usize>, hit: Hit) -> Finding {
    let severity = match hit.kind {
        "pipe-to-shell" | "allow-all" => Severity::High,
        _ => Severity::Medium,
    };
    let start = from.unwrap_or(0);
    let holding = |part: &str| {
        text.lines().skip(start).position(|l| !part.is_empty() && l.contains(part)).map(|row| row.saturating_add(start))
    };
    let whole = if from.is_none() { holding(&hit.what) } else { None };
    let row = whole.or_else(|| holding(&hit.near)).unwrap_or(start);
    let line = hit.line.unwrap_or_else(|| u32::try_from(row.saturating_add(1)).unwrap_or(u32::MAX));
    let key = format!("{}:{}", hit.kind, hit.what);
    Finding::new(ID, hit.kind, severity, rel, line, &key, &hit.message)
}
