//! The files agents load as instructions (#83): one list, read by every check
//! that asks what an agent is told — `doc-claims` (what they name),
//! `hidden-unicode` (what they hide) and `agent-config` (what they allow and
//! run). A file added here is covered by all three; a test plants the same
//! file for each and fails when one of them does not see it.
use serde_json::{Map, Value};

use super::context::Ctx;
use super::glob::matches_any;

#[cfg(test)]
mod tests;

/// By the names their tools read, at any depth (a glob with no slash matches
/// a basename anywhere). A skill is its whole folder: `SKILL.md`, the
/// references it loads and the scripts it runs.
pub const FILES: [&str; 11] = [
    "AGENTS.md",
    "CLAUDE.md",
    "GEMINI.md",
    ".claude/skills/**",
    ".claude/agents/**/*.md",
    ".claude/commands/**/*.md",
    ".github/copilot-instructions.md",
    ".github/instructions/**/*.md",
    ".cursor/rules/**",
    ".cursorrules",
    "*.mdc",
];

/// The committed agent settings whose format is documented: Claude Code's
/// project settings and MCP servers, and the MCP files of Cursor, VS Code and
/// Gemini CLI, Codex's hooks, and the hooks of a plugin, whose folder may be
/// anywhere. A local settings file is a developer's own and is not committed.
pub const SETTINGS: [&str; 7] = [
    ".claude/settings.json",
    ".mcp.json",
    ".cursor/mcp.json",
    ".vscode/mcp.json",
    ".gemini/settings.json",
    ".codex/hooks.json",
    "**/hooks/hooks.json",
];

/// The globs under `key` in `settings`, or `default` when it is not given.
pub fn globs(settings: &Map<String, Value>, key: &str, default: &[&str]) -> Vec<String> {
    match settings.get(key).and_then(Value::as_array) {
        Some(list) => list.iter().filter_map(Value::as_str).map(str::to_owned).collect(),
        None => default.iter().map(|g| (*g).to_owned()).collect(),
    }
}

/// The default list as globs.
pub fn files() -> Vec<String> {
    FILES.map(str::to_owned).to_vec()
}

/// `(rel, text)` of every file of the run matching `globs`, sorted: Markdown
/// whatever `exclude` says, as every document check reads it (a repository
/// excludes `.claude/**` from its code checks, not from what its agents
/// read), and any other file as the run reads it.
pub fn read(ctx: &Ctx, globs: &[String]) -> Vec<(String, String)> {
    let docs = ctx.markdown.iter().filter(|d| matches_any(&d.rel, globs)).map(|d| (d.rel.clone(), d.text.clone()));
    let others = ctx.read_others(globs).into_iter().filter(|(rel, _)| ctx.markdown_at(rel).is_none());
    let mut out: Vec<(String, String)> = docs.chain(others).collect();
    out.sort();
    out.dedup_by(|a, b| a.0 == b.0);
    out
}
