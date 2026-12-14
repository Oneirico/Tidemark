//! The lists of paths in `.tidemark/config.json` that say which files a run
//! reads, and as what: `exclude`, `tests`, `tooling` and `enter`.
use serde_json::Value;

use super::Config;

// Never authored source, or not source a person reads as code.
pub(super) const DEFAULT_EXCLUDE: &[&str] = &["docs/**", "openspec/**", "*.d.ts", "*.min.js"];
pub(super) const DEFAULT_TESTS: &[&str] = &[
    "**/test/**",
    "**/tests/**",
    "**/__tests__/**",
    "**/e2e/**",
    "**/fixtures/**",
    "*.test.*",
    "*.spec.*",
    "test_*.py",
    "*_test.py",
    "conftest.py",
    "*_test.go",
    "*.bats",
    "*.stories.*",
];
pub(super) const DEFAULT_TOOLING: &[&str] =
    &["dev/**", "scripts/**", "**/scripts/**", "infra/**", "bin/**", "tools/**"];

/// The lists of paths that say which files a run reads, and as what; false
/// when `key` is none of them.
pub(super) fn read_paths(config: &mut Config, key: &str, value: &Value, errors: &mut Vec<String>) -> bool {
    match key {
        "exclude" => config.exclude = merge_list(DEFAULT_EXCLUDE, strings(value, key, errors)),
        "tests" => config.tests = merge_list(DEFAULT_TESTS, strings(value, key, errors)),
        "tooling" => config.tooling = merge_list(DEFAULT_TOOLING, strings(value, key, errors)),
        // No defaults to extend: the defaults are the folders it overrides.
        "enter" => config.enter = strings(value, key, errors),
        _ => return false,
    }
    true
}

pub(super) fn owned(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_owned()).collect()
}

/// Lists in the file EXTEND the defaults unless the list starts with
/// "!defaults", which replaces them — the common case is adding a path, and
/// forgetting the defaults would silently scan node_modules' neighbours.
pub(super) fn merge_list(defaults: &[&str], given: Vec<String>) -> Vec<String> {
    match given.split_first() {
        Some((first, rest)) if first == "!defaults" => rest.to_vec(),
        _ => owned(defaults).into_iter().chain(given).collect(),
    }
}

/// A list of strings at `at`; what is not one is an error, and left out.
pub(super) fn strings(value: &Value, at: &str, errors: &mut Vec<String>) -> Vec<String> {
    let Some(items) = value.as_array() else {
        errors.push(format!("{at}: must be an array"));
        return Vec::new();
    };
    let mut out = Vec::new();
    for (i, item) in items.iter().enumerate() {
        match item.as_str() {
            Some(s) => out.push(s.to_owned()),
            None => errors.push(format!("{at}[{i}]: must be a string")),
        }
    }
    out
}
