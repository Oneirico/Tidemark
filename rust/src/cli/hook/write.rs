//! `tidemark hook write` (#88): Claude Code's PreToolUse hook on Write. A new
//! Markdown file outside `documents.homes` is refused before it exists, with
//! exit 2 and the reason on stderr, which Claude Code hands the agent instead
//! of writing the file. `doc-homes` reads the same list after the fact.
//!
//! Only a new file is refused. One already there is the check's to judge, and
//! the baseline's to remember: refusing to rewrite it would leave it as it was,
//! not gone. A path outside the repository, under a directory the walk skips,
//! or inside a nested repository is not this repository's to judge.
use std::path::{Component, Path, PathBuf};

use crate::checks::doc_homes::refusal;
use crate::checks::documents::is_markdown;
use crate::engine::config::load_config;
use crate::engine::files::walked;

/// What the hook answers: Claude Code's exit code and what goes on stderr.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Verdict {
    pub code: u8,
    pub err: String,
}

impl Verdict {
    fn allow() -> Verdict {
        Verdict { code: 0, err: String::new() }
    }
}

/// `tool_input.file_path` of Claude Code's PreToolUse input, if any.
pub(super) fn file_path(input: &serde_json::Value) -> Option<String> {
    let path = input.get("tool_input")?.get("file_path")?.as_str()?;
    (!path.is_empty()).then(|| path.to_owned())
}

/// `path` without `.` and `..`, as text: the file it names need not exist.
fn lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// `path` relative to `root`, forward slashes, when it is the repository's:
/// under `root`, in no directory the walk skips and no nested repository.
fn repository_path(root: &Path, path: &Path) -> Option<String> {
    let root = lexical(root);
    let abs = lexical(&root.join(path));
    let rel = abs.strip_prefix(&root).ok()?;
    let parts: Vec<&str> = rel.components().map(|c| c.as_os_str().to_str()).collect::<Option<_>>()?;
    let (_, dirs) = parts.split_last()?;
    let mut dir = root.clone();
    for name in dirs {
        dir.push(name);
        if !walked(name, &dir) {
            return None;
        }
    }
    Some(parts.join("/"))
}

/// The verdict on writing `path` (absolute, or relative to `root`).
pub(super) fn judge(root: &Path, path: &str) -> Verdict {
    let path = Path::new(path);
    let Some(rel) = repository_path(root, path) else { return Verdict::allow() };
    if !is_markdown(&rel) || root.join(&rel).symlink_metadata().is_ok() {
        return Verdict::allow();
    }
    let config = match load_config(root) {
        Ok(config) => config,
        // A broken config is the person's to fix; the agent is not stopped by it.
        Err(e) => return Verdict { code: 1, err: format!("tidemark: {e}") },
    };
    let Some(homes) = &config.documents.homes else { return Verdict::allow() };
    match refusal(homes, &rel) {
        Some(why) => Verdict { code: 2, err: format!("tidemark: not writing {rel}: {why}") },
        None => Verdict::allow(),
    }
}

#[cfg(test)]
mod tests;
