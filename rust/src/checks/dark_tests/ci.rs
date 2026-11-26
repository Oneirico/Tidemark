//! The text of the files that set the environment tests run with: CI
//! configuration, and whatever runner scripts the repository lists. Most are
//! not source (`.yml`, `Jenkinsfile`), so the run's files do not hold them;
//! they are read here, under the same rules the engine reads source by.
use std::path::Path;

use crate::checks::context::Ctx;
use crate::lang;

pub const DEFAULT: &[&str] =
    &[".github/workflows/**", ".gitlab-ci.yml", ".circleci/**", "Jenkinsfile", "azure-pipelines.yml", ".buildkite/**"];

// Never where CI is configured, and large enough to cost a walk.
const SKIPPED: &[&str] = &["node_modules", ".git", "target", ".venv", "venv", "__pycache__", "site-packages"];

// A file this large is generated, not configuration a person maintains.
const MAX_BYTES: u64 = 1024 * 1024;

/// A setting that must be a list of strings.
pub fn strings(value: &serde_json::Value) -> Option<Vec<String>> {
    value.as_array()?.iter().map(|v| v.as_str().map(str::to_owned)).collect()
}

/// Every CI file's text, joined: source files from the run, the rest from disk.
pub fn text(ctx: &Ctx, globs: &[String]) -> String {
    let mut out: Vec<String> =
        ctx.files.iter().filter(|f| matches_any(&f.rel, globs)).map(|f| f.text.clone()).collect();
    let mut found = Vec::new();
    walk(ctx.root, "", globs, &mut found);
    out.extend(found);
    out.join("\n")
}

/// Whether `text` names `variable` as a whole word.
pub fn names(text: &str, variable: &str) -> bool {
    let word = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
    text.match_indices(variable).any(|(at, _)| {
        let before = text.get(..at).and_then(|s| s.chars().next_back());
        let after = text.get(at.saturating_add(variable.len())..).and_then(|s| s.chars().next());
        !word(before) && !word(after)
    })
}

/// Non-source files under `dir` that match `globs`. A file or directory that
/// cannot be read is skipped: an unread CI file only makes the check report
/// more, never less.
fn walk(dir: &Path, prefix: &str, globs: &[String], out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else { continue };
        let rel = if prefix.is_empty() { name.clone() } else { format!("{prefix}/{name}") };
        // Symlinks are not followed: what they point at is not the repository's.
        let Ok(kind) = entry.file_type() else { continue };
        if kind.is_dir() && !SKIPPED.contains(&name.as_str()) {
            walk(&entry.path(), &rel, globs, out);
        } else if kind.is_file() && lang::pack_of(&rel).is_none() && matches_any(&rel, globs) {
            let small = entry.metadata().is_ok_and(|m| m.len() <= MAX_BYTES);
            if let Some(text) = small.then(|| std::fs::read_to_string(entry.path()).ok()).flatten() {
                out.push(text);
            }
        }
    }
}

/// Whether `path` matches any of `globs`, as the engine matches config
/// globs: `**` crosses directories, `*` and `?` do not, and a glob with no
/// slash matches a basename anywhere.
// The engine's matcher sits above the checks (cli → report → engine →
// checks); until it moves below them, this is its copy.
pub fn matches_any(path: &str, globs: &[String]) -> bool {
    let path: Vec<char> = path.chars().collect();
    globs.iter().any(|g| {
        let mut pattern: Vec<char> = Vec::new();
        if !g.contains('/') {
            pattern.extend("**/".chars());
        }
        pattern.extend(g.chars());
        matches(&pattern, &path)
    })
}

fn matches(pattern: &[char], path: &[char]) -> bool {
    match pattern {
        [] => path.is_empty(),
        ['*', '*', '/', rest @ ..] => {
            matches(rest, path)
                || path
                    .iter()
                    .enumerate()
                    .any(|(i, c)| *c == '/' && path.get(i + 1..).is_some_and(|after| matches(rest, after)))
        }
        ['*', '*', rest @ ..] => (0..=path.len()).any(|i| path.get(i..).is_some_and(|after| matches(rest, after))),
        ['*', rest @ ..] => {
            let run = path.iter().take_while(|c| **c != '/').count();
            (0..=run).any(|i| path.get(i..).is_some_and(|after| matches(rest, after)))
        }
        ['?', rest @ ..] => match path {
            [c, after @ ..] if *c != '/' => matches(rest, after),
            _ => false,
        },
        [p, rest @ ..] => match path {
            [c, after @ ..] if c == p => matches(rest, after),
            _ => false,
        },
    }
}
