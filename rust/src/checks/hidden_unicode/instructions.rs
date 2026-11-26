//! The files agents load as instructions, whatever their extension: not
//! source, so no pack reads them and the engine does not hand them over.
use std::path::Path;

use crate::engine::config::load_config;
use crate::engine::glob::matches_any;
use crate::lang::pack_of;

pub const DEFAULT: &[&str] = &[
    "AGENTS.md",
    "**/AGENTS.md",
    "CLAUDE.md",
    "**/CLAUDE.md",
    ".cursor/rules/**",
    ".cursorrules",
    ".github/copilot-instructions.md",
    ".claude/**",
    "**/*.mdc",
];

// Never authored by the repository: dependencies and build output.
const SKIPPED_DIRS: &[&str] = &[".git", "node_modules", "dist", "build", "target", "vendor", ".venv", "venv"];

// An instruction file this large is generated, not written for an agent to read.
const MAX_BYTES: u64 = 1024 * 1024;

/// `(rel, text)` of every UTF-8 file under `root` matching `globs`, that the
/// config does not exclude and no pack reads (those are scanned as source).
pub fn read(root: &Path, globs: &[String]) -> Vec<(String, String)> {
    if globs.is_empty() {
        return Vec::new();
    }
    let exclude = load_config(root).map(|c| c.exclude).unwrap_or_default();
    let mut out = Vec::new();
    walk(root, "", &mut |rel, path| {
        if matches_any(rel, globs) && !matches_any(rel, &exclude) && pack_of(rel).is_none() {
            let small = std::fs::metadata(path).is_ok_and(|m| m.len() <= MAX_BYTES);
            if let Some(text) = small.then(|| std::fs::read_to_string(path).ok()).flatten() {
                out.push((rel.to_owned(), text));
            }
        }
    });
    out.sort();
    out
}

/// Every file under `dir`; symlinks are not followed, as the engine does not.
fn walk(dir: &Path, prefix: &str, visit: &mut dyn FnMut(&str, &Path)) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else { continue };
        let rel = if prefix.is_empty() { name.clone() } else { format!("{prefix}/{name}") };
        let Ok(kind) = entry.file_type() else { continue };
        if kind.is_dir() && !SKIPPED_DIRS.contains(&name.as_str()) {
            walk(&entry.path(), &rel, visit);
        } else if kind.is_file() {
            visit(&rel, &entry.path());
        }
    }
}
