//! The text of the files that set the environment tests run with: CI
//! configuration, and whatever runner scripts the repository lists. Most are
//! not source (`.yml`, `Jenkinsfile`): the engine lists them as the run's
//! other files, under the same exclusions as source.
use crate::checks::context::Ctx;
use crate::checks::glob::matches_any;

pub const DEFAULT: &[&str] =
    &[".github/workflows/**", ".gitlab-ci.yml", ".circleci/**", "Jenkinsfile", "azure-pipelines.yml", ".buildkite/**"];

/// A setting that must be a list of strings.
pub fn strings(value: &serde_json::Value) -> Option<Vec<String>> {
    value.as_array()?.iter().map(|v| v.as_str().map(str::to_owned)).collect()
}

/// Every CI file's text, joined: source files from the run, the rest from disk.
pub fn text(ctx: &Ctx, globs: &[String]) -> String {
    let mut out: Vec<String> =
        ctx.files.iter().filter(|f| matches_any(&f.rel, globs)).map(|f| f.text.clone()).collect();
    out.extend(ctx.read_others(globs).into_iter().map(|(_, text)| text));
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
