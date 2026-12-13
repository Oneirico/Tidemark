//! `dead-policy` (#152). A file that states policy by path — `CODEOWNERS`,
//! `.gitattributes`, and the ignore lists a repository names — holding a
//! path that matches no file: the trace of a rename that lost its owner or
//! its rule, and a policy nobody is under.
//!
//! Only a pattern that names a path is judged: one with a `/` in it
//! (`/src/gone/`, `docs/*.md`). A bare name or extension (`*.png`, `dist`)
//! is a policy for whatever may come, and passes. A negation, a character
//! class and a pattern under a submodule are not judged. Patterns read with
//! gitignore's anchoring: a leading `/` or an inner `/` anchors to the file's
//! folder (CODEOWNERS': the root), a trailing `/` is a folder.
use serde_json::{Map, Value};

use super::context::Ctx;
use super::fields::{Problems, list};
use super::finding::{Finding, Severity};
use super::glob::matches_any;
use super::{Check, Output};

#[cfg(test)]
mod tests;

pub struct DeadPolicy;

const ID: &str = "dead-policy";
const FILES: &str = "files";
const OWNERS: [&str; 3] = ["CODEOWNERS", ".github/CODEOWNERS", "docs/CODEOWNERS"];
const ATTRIBUTES: &str = ".gitattributes";

impl Check for DeadPolicy {
    fn id(&self) -> &'static str {
        ID
    }
    fn title(&self) -> &'static str {
        "Policy by path covers a path that exists"
    }
    fn description(&self) -> &'static str {
        "A path in CODEOWNERS, .gitattributes or a named ignore list that matches no file in the tree."
    }
    fn reads(&self) -> super::Reads {
        super::Reads::NoSource
    }
    fn per_file(&self) -> bool {
        false
    }
    fn validate(&self, settings: &Map<String, Value>) -> Result<(), String> {
        let mut problems = Problems::default();
        problems.unknown(settings, &[FILES], "");
        problems.strings(settings, FILES, "");
        problems.into_result(())
    }
    fn settings(&self) -> Value {
        serde_json::json!({
            FILES: list("Globs of more files of gitignore-style patterns to judge, e.g. `.prettierignore` (default none: an ignore list often names what is built, never committed)."),
        })
    }
    fn run(&self, ctx: &Ctx, settings: &Map<String, Value>) -> Vec<Output> {
        let extra: Vec<String> = settings
            .get(FILES)
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).map(str::to_owned).collect())
            .unwrap_or_default();
        let mut globs: Vec<String> = OWNERS.iter().chain([&ATTRIBUTES]).map(|g| (*g).to_owned()).collect();
        globs.extend(extra);
        let mut modules = submodules(ctx);
        modules.extend(ctx.skipped.iter().cloned());
        let mut out = Vec::new();
        // GitHub reads CODEOWNERS in three places only; another is a template.
        let read = ctx
            .read_tree(&globs)
            .into_iter()
            .filter(|(rel, _)| !rel.ends_with("CODEOWNERS") || OWNERS.contains(&rel.as_str()));
        for (rel, text) in read {
            let base = if OWNERS.contains(&rel.as_str()) { "" } else { rel.rsplit_once('/').map_or("", |(d, _)| d) };
            for (i, pattern) in patterns(&text) {
                let Some(glob) = anchored(&pattern, base) else { continue };
                if modules.iter().any(|m| glob == *m || glob.starts_with(&format!("{m}/"))) {
                    continue;
                }
                let covers = |f: &String| matches_any(f, &[glob.clone(), format!("{glob}/**")]);
                if !ctx.tree.iter().any(covers) {
                    let message =
                        format!("`{pattern}` matches no file: the path moved or is gone; correct or remove the line.");
                    let key = format!("dead-pattern:{pattern}");
                    let line = u32::try_from(i + 1).unwrap_or(u32::MAX);
                    out.push(Output::Finding(Finding::new(
                        ID,
                        "dead-pattern",
                        Severity::Low,
                        &rel,
                        line,
                        &key,
                        &message,
                    )));
                }
            }
        }
        out
    }
}

/// `.gitmodules`' paths: what is under one is another repository's tree.
fn submodules(ctx: &Ctx) -> Vec<String> {
    let text: String = ctx.read_tree(&[".gitmodules".to_owned()]).into_iter().map(|(_, t)| t).collect();
    let path = |l: &str| l.trim().strip_prefix("path")?.trim().strip_prefix('=').map(|p| p.trim().to_owned());
    text.lines().filter_map(path).collect()
}

/// Each line's pattern, its first word, with the line's index.
fn patterns(text: &str) -> Vec<(usize, String)> {
    let first = |line: &str| line.split_whitespace().next().map(|w| w.trim_matches('"').to_owned());
    let lines = text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty() && !l.trim_start().starts_with('#'));
    lines.filter_map(|(i, l)| first(l).map(|p| (i, p))).collect()
}

/// The pattern as a glob from the root, or None when it is not judged.
fn anchored(pattern: &str, base: &str) -> Option<String> {
    let body = pattern.trim_end_matches('/');
    let names_a_path = body.trim_start_matches('/').trim_start_matches("**/").contains('/');
    if pattern.starts_with('!') || pattern.contains(['[', '\\']) || !names_a_path {
        return None;
    }
    let body = body.trim_start_matches('/');
    Some(if base.is_empty() { body.to_owned() } else { format!("{base}/{body}") })
}
