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
//! `missing-script`).
//!
//! Static: nothing is fetched or run. Keys name what was found, never where.
use serde_json::{Map, Value};

use super::context::Ctx;
use super::fields::{Problems, list};
use super::finding::{Finding, Severity};
use super::instructions;
use super::{Check, Output};

mod read;
mod rules;
mod skills;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_skills;

use read::Item;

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
            FILES: list("Globs of the agent settings files to read. Replaces the default list (`.claude/settings.json`, `.mcp.json`, `.cursor/mcp.json`, `.vscode/mcp.json`, `.gemini/settings.json`)."),
            INSTRUCTIONS: list("Globs of the files agents load as instructions, whose front matter, shell blocks and bundled scripts are read. Replaces the default list, the one doc-claims and hidden-unicode read (AGENTS.md, CLAUDE.md, .claude/skills/**, .claude/agents, .claude/commands, …)."),
        })
    }
    fn run(&self, ctx: &Ctx, settings: &Map<String, Value>) -> Vec<Output> {
        let exists = |rel: &str| present(ctx, rel);
        // Read whatever `exclude` says: a repository excludes `.claude/**` from
        // the code checks, not from what its agents are allowed to run.
        let configs = ctx.read_tree(&instructions::globs(settings, FILES, &instructions::SETTINGS));
        let taught = ctx.read_tree(&instructions::globs(settings, INSTRUCTIONS, &instructions::FILES));
        let skills = skills::skill_dirs(taught.iter().map(|(rel, _)| rel.as_str()));
        let read = configs.into_iter().map(|(rel, text)| (read::items(&text), rel, text));
        let taught = taught.into_iter().map(|(rel, text)| (skills::items(&rel, &text, &skills), rel, text));
        let mut out = Vec::new();
        for (items, rel, text) in read.chain(taught) {
            let mut found: Vec<Finding> =
                items.iter().flat_map(|item| judge(item, &exists)).map(|h| finding(&rel, &text, h)).collect();
            // JSON objects are read in key order: the file's order reads better.
            found.sort_by_key(|f| f.line);
            out.extend(found);
        }
        out.into_iter().map(Output::Finding).collect()
    }
}

/// Whether `rel` is a file or a folder in the tree, or under a folder the
/// walk did not enter.
fn present(ctx: &Ctx, rel: &str) -> bool {
    let folder = format!("{rel}/");
    let file = ctx.tree.binary_search_by(|t| t.as_str().cmp(rel)).is_ok();
    let at = ctx.tree.partition_point(|t| *t < folder);
    let under = ctx.tree.get(at).is_some_and(|t| t.starts_with(&folder));
    file || under || ctx.skipped.iter().any(|s| rel.starts_with(&format!("{s}/")))
}

/// One thing found: its kind, what it is (the key's body), the text to find
/// its line by, and the message.
pub(super) struct Hit {
    kind: &'static str,
    what: String,
    near: String,
    message: String,
}

fn judge(item: &Item, exists: &dyn Fn(&str) -> bool) -> Vec<Hit> {
    match item {
        Item::Command { text, cwd } => command(text, cwd.as_deref(), exists),
        // What a script runs by path is the script's business: only a download is judged.
        Item::Bundled(line) => piped(line).into_iter().collect(),
        Item::Skill { text, dir } => {
            // Missing only when it is neither in the skill's folder nor at the root.
            let at_root = command(text, None, exists);
            let mut hits = command(text, Some(dir), exists);
            hits.retain(|h| h.kind != "missing-script" || at_root.iter().any(|r| r.kind == h.kind && r.near == h.near));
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
            }));
            hits
        }
        Item::Allow(entry) => rules::allows_all(entry)
            .then(|| Hit {
                kind: "allow-all",
                what: entry.clone(),
                near: entry.clone(),
                message: format!("`{entry}` allows every shell command: name the commands meant (`Bash(npm test)`)."),
            })
            .into_iter()
            .collect(),
        Item::Mode(mode) => (mode == "bypassPermissions")
            .then(|| Hit {
                kind: "allow-all",
                what: mode.clone(),
                near: mode.clone(),
                message: format!("`defaultMode: {mode}` in a committed file lets every agent here act unasked: leave the mode to each developer."),
            })
            .into_iter()
            .collect(),
    }
}

fn piped(text: &str) -> Option<Hit> {
    rules::pipes_to_shell(text).map(|pipe| Hit {
        kind: "pipe-to-shell",
        message: format!(
            "`{pipe}` runs whatever the server sends today, on every machine that loads this: download a pinned file and check its hash, or vendor it."
        ),
        near: pipe.split_whitespace().next().unwrap_or_default().to_owned(),
        what: pipe,
    })
}

fn command(text: &str, cwd: Option<&str>, exists: &dyn Fn(&str) -> bool) -> Vec<Hit> {
    let mut hits: Vec<Hit> = piped(text).into_iter().collect();
    for (written, path) in rules::scripts(text, cwd) {
        if !exists(&path) {
            hits.push(Hit {
                kind: "missing-script",
                message: format!("`{written}` is not in the tree: the command fails, or runs what is put there later."),
                near: written,
                what: path,
            });
        }
    }
    hits
}

fn finding(rel: &str, text: &str, hit: Hit) -> Finding {
    let severity = match hit.kind {
        "pipe-to-shell" | "allow-all" => Severity::High,
        _ => Severity::Medium,
    };
    let row = text.lines().position(|l| !hit.near.is_empty() && l.contains(&hit.near)).unwrap_or(0);
    let line = u32::try_from(row + 1).unwrap_or(u32::MAX);
    let key = format!("{}:{}", hit.kind, hit.what);
    Finding::new(ID, hit.kind, severity, rel, line, &key, &hit.message)
}
