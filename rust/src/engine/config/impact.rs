//! `impact` (#54, ADR-0006): what `tidemark impact` treats as a test file,
//! the source roots no manifest names, and the links between paths that are
//! not imports. Read only by `impact`; nothing gates on it.
use serde_json::Value;

use super::{merge_list, owned, strings};

/// A test file by its own name, not by its folder (ADR-0006 §2.3): a helper
/// under `test/` is walked through, not stopped at.
pub const DEFAULT_IMPACT_TESTS: &[&str] = &[
    "*.test.*",
    "*.spec.*",
    "test_*.py",
    "*_test.py",
    "*_test.go",
    "tests.rs",
    "tests_*.rs",
    "*_tests.rs",
    "runtests.jl",
    "test_*.sh",
    "*_test.sh",
    "*.bats",
];

#[derive(Clone, Debug, PartialEq)]
pub struct ImpactSettings {
    /// Where the walk from a changed file stops: the tests to run.
    pub tests: Vec<String>,
    /// Directories bare imports resolve against, beside the manifests' own.
    pub roots: Vec<String>,
    pub rules: Vec<ImpactRule>,
}

impl Default for ImpactSettings {
    fn default() -> ImpactSettings {
        ImpactSettings { tests: owned(DEFAULT_IMPACT_TESTS), roots: Vec::new(), rules: Vec::new() }
    }
}

/// A link that is not an import: a change under `when` affects `tests`,
/// and the suites a consumer defines.
#[derive(Clone, Debug, PartialEq)]
pub struct ImpactRule {
    pub name: String,
    pub when: Vec<String>,
    pub tests: Vec<String>,
    pub suites: Vec<String>,
}

pub(super) fn read_impact(value: &Value, errors: &mut Vec<String>) -> ImpactSettings {
    let mut out = ImpactSettings::default();
    let Some(fields) = value.as_object() else {
        errors.push("impact: must be an object".to_owned());
        return out;
    };
    for (key, v) in fields {
        let at = format!("impact.{key}");
        match key.as_str() {
            "tests" => out.tests = merge_list(DEFAULT_IMPACT_TESTS, strings(v, &at, errors)),
            "roots" => out.roots = strings(v, &at, errors),
            "rules" => out.rules = rules(v, errors),
            _ => errors.push(format!("{at}: unknown setting")),
        }
    }
    out
}

fn rules(value: &Value, errors: &mut Vec<String>) -> Vec<ImpactRule> {
    let Some(items) = value.as_array() else {
        errors.push("impact.rules: must be an array".to_owned());
        return Vec::new();
    };
    items.iter().enumerate().filter_map(|(i, v)| rule(v, &format!("impact.rules[{i}]"), errors)).collect()
}

fn rule(value: &Value, at: &str, errors: &mut Vec<String>) -> Option<ImpactRule> {
    let Some(fields) = value.as_object() else {
        errors.push(format!("{at}: must be an object"));
        return None;
    };
    let mut out = ImpactRule { name: String::new(), when: Vec::new(), tests: Vec::new(), suites: Vec::new() };
    let before = errors.len();
    for (key, v) in fields {
        let here = format!("{at}.{key}");
        match key.as_str() {
            "name" => match v.as_str() {
                Some(s) => out.name = s.to_owned(),
                None => errors.push(format!("{here}: must be a string")),
            },
            "when" => out.when = strings(v, &here, errors),
            "tests" => out.tests = strings(v, &here, errors),
            "suites" => out.suites = strings(v, &here, errors),
            // For the reader of the file; Tidemark does not read it.
            "because" if v.is_string() => {}
            "because" => errors.push(format!("{here}: must be a string")),
            _ => errors.push(format!("{here}: unknown setting")),
        }
    }
    if out.name.trim().is_empty() {
        errors.push(format!("{at}: needs a name"));
    }
    if out.when.is_empty() {
        errors.push(format!("{at}: needs `when`, the changed paths it matches"));
    }
    if out.tests.is_empty() && out.suites.is_empty() {
        errors.push(format!("{at}: needs `tests` or `suites`"));
    }
    (errors.len() == before).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn read(v: Value) -> (ImpactSettings, Vec<String>) {
        let mut errors = Vec::new();
        (read_impact(&v, &mut errors), errors)
    }

    #[test]
    fn tests_extend_the_defaults_and_a_rule_is_read_whole() {
        let (s, errors) = read(json!({
            "tests": ["*.e2e.ts"],
            "roots": ["src"],
            "rules": [{ "name": "m", "when": ["db/**"], "suites": ["db"], "because": "tables" }],
        }));
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(s.tests.last().map(String::as_str), Some("*.e2e.ts"));
        assert_eq!(s.tests.len(), DEFAULT_IMPACT_TESTS.len() + 1);
        assert_eq!(s.roots, ["src"]);
        let rule = ImpactRule {
            name: "m".to_owned(),
            when: vec!["db/**".to_owned()],
            tests: Vec::new(),
            suites: vec!["db".to_owned()],
        };
        assert_eq!(s.rules, [rule]);
        let (s, _) = read(json!({ "tests": ["!defaults", "*.check.py"] }));
        assert_eq!(s.tests, ["*.check.py"]);
    }

    #[test]
    fn a_rule_without_a_name_a_when_or_anything_to_add_is_refused_and_so_is_a_misspelt_key() {
        let (s, errors) = read(json!({
            "rules": [{ "when": ["a/**"], "tests": ["t.py"] }, { "name": "x", "tests": ["t.py"] }, { "name": "y", "when": ["a"] },
                      { "name": "z", "when": ["a"], "test": ["t.py"] }],
            "root": ["src"],
        }));
        assert!(s.rules.is_empty());
        assert_eq!(
            errors,
            [
                "impact.root: unknown setting",
                "impact.rules[0]: needs a name",
                "impact.rules[1]: needs `when`, the changed paths it matches",
                "impact.rules[2]: needs `tests` or `suites`",
                "impact.rules[3].test: unknown setting",
                "impact.rules[3]: needs `tests` or `suites`",
            ]
        );
    }
}
