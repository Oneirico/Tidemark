//! A repository's settings for Tidemark: `.tidemark/config.json` at its root.
//! Everything that names the repository — its domains, its layers, its paths —
//! lives there, never in Tidemark's code. Missing file = the defaults.
use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{Map, Value};

use crate::checks::documents::Documents;
use crate::checks::finding::Severity;
use crate::engine::Error;

mod coverage;
mod documents;
mod impact;
mod mutate;
mod packages;
mod report_only;
mod strict;
use coverage::read_coverage;
pub use coverage::{CoverageSettings, Layer, PerTest};
use documents::read_documents;
use impact::read_impact;
pub use impact::{DEFAULT_IMPACT_TESTS, ImpactRule, ImpactSettings};
use mutate::read_mutate;
pub use mutate::{MutateCommand, MutateSettings, mutate_settings};
pub use packages::{Package, Part, inside, parts};
use report_only::take_report_only;
pub use report_only::{ReportOnly, ReportOnlyCheck, apply_report_only, report_only_schema};
use strict::read_strict;

pub const CONFIG_DIR: &str = ".tidemark";
pub const CONFIG_FILE: &str = "config.json";
pub const BASELINE_FILE: &str = "baseline.json";

// Never authored source, or not source a person reads as code.
const DEFAULT_EXCLUDE: &[&str] = &["docs/**", "openspec/**", "*.d.ts", "*.min.js"];
const DEFAULT_TESTS: &[&str] = &[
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
const DEFAULT_TOOLING: &[&str] = &["dev/**", "scripts/**", "**/scripts/**", "infra/**", "bin/**", "tools/**"];

/// A check switched off (`false`), or on with its settings (`{}` or `true` = defaults).
#[derive(Clone, Debug, PartialEq)]
pub enum CheckSetting {
    Off,
    On {
        exclude: Vec<String>,
        /// Everything but `exclude`, already accepted by the check's `validate`.
        settings: serde_json::Map<String, serde_json::Value>,
    },
}

/// `sarif.<driver>`: how an imported tool's findings are read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SarifSettings {
    pub severity: BTreeMap<String, Severity>,
    pub exclude: Vec<String>,
    pub no_accept: Option<bool>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub own_domains: Vec<String>,
    /// Defaults extended by the file, or replaced when its list starts with "!defaults".
    pub exclude: Vec<String>,
    pub tests: Vec<String>,
    pub tooling: Vec<String>,
    /// Only the checks the file names; an unnamed check is on with its defaults.
    pub checks: BTreeMap<String, CheckSetting>,
    pub sarif: BTreeMap<String, SarifSettings>,
    /// As written, and checked when the file is read; `mutate_settings`
    /// types it. Only `tidemark mutate` reads it.
    pub mutate: serde_json::Value,
    /// Which Markdown files are decision records, specs and changes (#86).
    pub documents: Documents,
    /// The test layers' LCOV files (#92); read only with `--coverage`.
    pub coverage: CoverageSettings,
    /// What `tidemark impact` treats as a test, and its rules (#54).
    pub impact: ImpactSettings,
    /// The packages' own configs (#42), sorted by folder; empty without `packages`.
    pub packages: Vec<Package>,
    /// `baseline.strict` (#87): `check` fails while an entry that fell is
    /// still recorded at its old, higher value.
    pub strict: bool,
    /// The checks in report-only mode (#91), by id: set only at the root.
    pub report_only: BTreeMap<String, ReportOnly>,
}

impl Config {
    /// The setting for `id`: what the file says, else on with defaults.
    pub fn check(&self, id: &str) -> CheckSetting {
        self.checks
            .get(id)
            .cloned()
            .unwrap_or(CheckSetting::On { exclude: Vec::new(), settings: serde_json::Map::new() })
    }
}

/// Read `root/.tidemark/config.json`. Unknown keys, at any depth, are refused,
/// as is a check id no check has.
pub fn load_config(root: &Path) -> Result<Config, Error> {
    let name = format!("{CONFIG_DIR}/{CONFIG_FILE}");
    let file = match std::fs::read(root.join(CONFIG_DIR).join(CONFIG_FILE)) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| Error::Config(format!("{name}: {e}")))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Value::Object(Map::new()),
        Err(e) => return Err(Error::Config(format!("{name}: {e}"))),
    };
    // Every key, at every depth: a misspelt setting must not fall back silently
    // to its default — the very habit Tidemark flags in other people's code (#13).
    let mut errors = Vec::new();
    let mut config = read_config(&file, &mut errors);
    if errors.is_empty() {
        if let Some(globs) = file.get("packages") {
            config.packages = packages::load_packages(root, &config, globs)?;
        }
        return Ok(config);
    }
    let lines: Vec<String> = errors.iter().map(|e| format!("  {e}")).collect();
    Err(Error::Config(format!("{name}:\n{}", lines.join("\n"))))
}

fn read_config(file: &Value, errors: &mut Vec<String>) -> Config {
    let mut config = Config {
        own_domains: Vec::new(),
        exclude: owned(DEFAULT_EXCLUDE),
        tests: owned(DEFAULT_TESTS),
        tooling: owned(DEFAULT_TOOLING),
        checks: BTreeMap::new(),
        sarif: BTreeMap::new(),
        mutate: Value::Object(Map::new()),
        documents: Documents::default(),
        coverage: CoverageSettings::default(),
        impact: ImpactSettings::default(),
        packages: Vec::new(),
        strict: false,
        report_only: BTreeMap::new(),
    };
    let Some(top) = file.as_object() else {
        errors.push("(root): must be an object".to_owned());
        return config;
    };
    for (key, value) in top {
        match key.as_str() {
            // Lets an editor find the schema; Tidemark itself does not read it.
            "$schema" if !value.is_string() => errors.push("$schema: must be a string".to_owned()),
            "$schema" => {}
            "ownDomains" => config.own_domains = strings(value, key, errors),
            "exclude" => config.exclude = merge_list(DEFAULT_EXCLUDE, strings(value, key, errors)),
            "tests" => config.tests = merge_list(DEFAULT_TESTS, strings(value, key, errors)),
            "tooling" => config.tooling = merge_list(DEFAULT_TOOLING, strings(value, key, errors)),
            "checks" => (config.checks, config.report_only) = checks(value, errors),
            "sarif" => config.sarif = sarif(value, errors),
            "documents" => config.documents = read_documents(value, errors),
            _ if read_command_section(&mut config, key, value, errors) => {}
            _ => errors.push(format!("{key}: unknown setting")),
        }
    }
    config
}

/// The sections only one command reads (`--coverage`, `mutate`, `impact`,
/// `baseline` for `check`);
/// false when `key` is none of them.
fn read_command_section(config: &mut Config, key: &str, value: &Value, errors: &mut Vec<String>) -> bool {
    match key {
        "coverage" => config.coverage = read_coverage(value, errors),
        "impact" => config.impact = read_impact(value, errors),
        "baseline" => config.strict = read_strict(value, errors),
        // Read once the rest is known to be right: a package inherits it (#42).
        "packages" => {}
        "mutate" => {
            read_mutate(value, errors);
            config.mutate = value.clone();
        }
        _ => return false,
    }
    true
}

fn owned(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_owned()).collect()
}

/// Lists in the file EXTEND the defaults unless the list starts with
/// "!defaults", which replaces them — the common case is adding a path, and
/// forgetting the defaults would silently scan node_modules' neighbours.
fn merge_list(defaults: &[&str], given: Vec<String>) -> Vec<String> {
    match given.split_first() {
        Some((first, rest)) if first == "!defaults" => rest.to_vec(),
        _ => owned(defaults).into_iter().chain(given).collect(),
    }
}

/// A list of strings at `at`; what is not one is an error, and left out.
fn strings(value: &Value, at: &str, errors: &mut Vec<String>) -> Vec<String> {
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

/// Each check's setting, and the checks in report-only mode.
fn checks(value: &Value, errors: &mut Vec<String>) -> (BTreeMap<String, CheckSetting>, BTreeMap<String, ReportOnly>) {
    let mut out = BTreeMap::new();
    let mut report_only = BTreeMap::new();
    let Some(entries) = value.as_object() else {
        errors.push("checks: must be an object".to_owned());
        return (out, report_only);
    };
    for (id, setting) in entries {
        let at = format!("checks.{id}");
        let Some(check) = crate::checks::by_id(id) else {
            errors.push(format!("{at}: unknown check"));
            continue;
        };
        let (exclude, settings) = match setting {
            Value::Bool(false) => {
                out.insert(id.clone(), CheckSetting::Off);
                continue;
            }
            Value::Bool(true) => (Vec::new(), Map::new()),
            Value::Object(fields) => {
                let mut settings = fields.clone();
                let exclude = settings.remove("exclude").map(|v| strings(&v, &format!("{at}.exclude"), errors));
                if let Some(r) = take_report_only(&mut settings, &at, errors) {
                    report_only.insert(id.clone(), r);
                }
                (exclude.unwrap_or_default(), settings)
            }
            _ => {
                errors.push(format!("{at}: must be false, true or an object"));
                continue;
            }
        };
        // A check names the setting it refuses, one problem a line; the path
        // to the check is the engine's to add, so every error reads the same.
        match check.validate(&settings) {
            Ok(()) => {
                out.insert(id.clone(), CheckSetting::On { exclude, settings });
            }
            Err(e) => errors.extend(e.lines().map(|line| format!("{at}.{line}"))),
        }
    }
    (out, report_only)
}

fn sarif(value: &Value, errors: &mut Vec<String>) -> BTreeMap<String, SarifSettings> {
    let mut out = BTreeMap::new();
    let Some(drivers) = value.as_object() else {
        errors.push("sarif: must be an object".to_owned());
        return out;
    };
    for (driver, setting) in drivers {
        let at = format!("sarif.{driver}");
        let Some(fields) = setting.as_object() else {
            errors.push(format!("{at}: must be an object"));
            continue;
        };
        let mut s = SarifSettings::default();
        for (key, v) in fields {
            let here = format!("{at}.{key}");
            match key.as_str() {
                "severity" => s.severity = severities(v, &here, errors),
                "exclude" => s.exclude = strings(v, &here, errors),
                "noAccept" => match v.as_bool() {
                    Some(b) => s.no_accept = Some(b),
                    None => errors.push(format!("{here}: must be a boolean")),
                },
                _ => errors.push(format!("{here}: unknown setting")),
            }
        }
        out.insert(driver.clone(), s);
    }
    out
}

fn severities(value: &Value, at: &str, errors: &mut Vec<String>) -> BTreeMap<String, Severity> {
    let mut out = BTreeMap::new();
    let Some(rules) = value.as_object() else {
        errors.push(format!("{at}: must be an object"));
        return out;
    };
    for (rule, v) in rules {
        match Severity::ALL.into_iter().find(|s| v.as_str() == Some(s.as_str())) {
            Some(severity) => {
                out.insert(rule.clone(), severity);
            }
            None => errors.push(format!("{at}.{rule}: must be one of \"high\", \"medium\", \"low\"")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    struct Repo(PathBuf);
    impl Drop for Repo {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn repo(config: Option<&str>) -> Repo {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let root = std::env::temp_dir().join(format!("tidemark-config-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join(CONFIG_DIR)).unwrap();
        if let Some(text) = config {
            std::fs::write(root.join(CONFIG_DIR).join(CONFIG_FILE), text).unwrap();
        }
        Repo(root)
    }

    fn load(text: &str) -> Result<Config, Error> {
        load_config(&repo(Some(text)).0)
    }

    fn refused(text: &str) -> String {
        match load(text) {
            Err(Error::Config(m)) => {
                assert!(m.starts_with(".tidemark/config.json:"), "{m}");
                m
            }
            other => panic!("expected a config error, got {other:?}"),
        }
    }

    #[test]
    fn a_missing_file_is_the_defaults() {
        let c = load_config(&repo(None).0).unwrap();
        assert_eq!(c.exclude, owned(DEFAULT_EXCLUDE));
        assert_eq!(c.tests, owned(DEFAULT_TESTS));
        assert_eq!(c.tooling, owned(DEFAULT_TOOLING));
        assert!(c.own_domains.is_empty() && c.checks.is_empty() && c.sarif.is_empty());
        assert_eq!(c.check("parse"), CheckSetting::On { exclude: Vec::new(), settings: Map::new() });
        assert_eq!(load("{}").unwrap(), c);
    }

    #[test]
    fn invalid_json_names_the_file() {
        let m = refused("{ not json");
        assert!(!m.contains('\n'), "one line: {m}");
        assert!(refused("[]").contains("(root): must be an object"));
    }

    #[test]
    fn unknown_keys_are_refused_at_every_depth() {
        assert!(refused(r#"{"checkz": {}}"#).contains("checkz: unknown setting"));
        let m = refused(r#"{"sarif": {"gitleaks": {"noAcept": true, "severity": {"r": "hgh"}}}}"#);
        assert!(m.contains("sarif.gitleaks.noAcept: unknown setting"), "{m}");
        assert!(m.contains("sarif.gitleaks.severity.r: must be one of"), "{m}");
        // Every problem is reported, not just the first.
        let m = refused(r#"{"exclud": [], "tests": "x", "tooling": [1]}"#);
        assert!(m.contains("  exclud: unknown setting"), "{m}");
        assert!(m.contains("  tests: must be an array"), "{m}");
        assert!(m.contains("  tooling[0]: must be a string"), "{m}");
    }

    #[test]
    fn the_known_keys_are_accepted() {
        let c = load(
            r#"{"$schema": "x", "ownDomains": ["acme.io"], "mutate": {"max": 5},
                "sarif": {"gitleaks": {"severity": {"r": "low"}, "exclude": ["a/**"], "noAccept": false}}}"#,
        )
        .unwrap();
        assert_eq!(c.own_domains, vec!["acme.io".to_owned()]);
        assert_eq!(c.mutate, serde_json::json!({"max": 5}));
        let s = c.sarif.get("gitleaks").unwrap();
        assert_eq!(s.severity.get("r"), Some(&Severity::Low));
        assert_eq!((s.exclude.clone(), s.no_accept), (vec!["a/**".to_owned()], Some(false)));
        assert!(refused(r#"{"$schema": 1}"#).contains("$schema: must be a string"));
        assert!(refused(r#"{"mutate": []}"#).contains("mutate: must be an object"));
    }

    #[test]
    fn mutate_is_typed_and_a_misspelt_or_escaping_setting_is_refused() {
        let c = load(
            r#"{"mutate": {"max": 3, "link": ["deps"], "commands": [
                {"tests": ["test/**"], "run": ["node", "--test", "{file}"], "cwd": "svc", "timeout": 1.5}]}}"#,
        )
        .unwrap();
        let s = mutate_settings(&c.mutate).unwrap();
        assert_eq!((s.max, s.link), (Some(3), vec!["deps".to_owned()]));
        let cmd = MutateCommand {
            tests: vec!["test/**".to_owned()],
            run: owned(&["node", "--test", "{file}"]),
            cwd: Some("svc".to_owned()),
            timeout: Some(1.5),
        };
        assert_eq!(s.commands, vec![cmd]);
        assert_eq!(mutate_settings(&Value::Null).unwrap(), MutateSettings::default());
        let m = refused(
            r#"{"mutate": {"maks": 1, "max": 0, "commands": [{"tests": [], "run": []},
                {"tests": [], "run": ["x"], "cwd": "../up"}, {"tests": [], "run": ["x"], "cwd": "/abs"},
                {"tests": [], "run": ["x"], "timeout": -1}, {"tests": [], "run": ["x"], "shell": true}, {"run": ["x"]}]}}"#,
        );
        for want in [
            "mutate.maks: unknown setting",
            "mutate.max: must be a positive integer",
            "mutate.commands[0].run: required",
            "mutate.commands[1].cwd: must be a relative path",
            "mutate.commands[2].cwd: must be a relative path",
            "mutate.commands[3].timeout: must be a positive number",
            "mutate.commands[4].shell: unknown setting",
            "mutate.commands[5].tests: required",
        ] {
            assert!(m.contains(want), "{want}: {m}");
        }
        // The nearest case that must pass: `./svc` is inside.
        assert!(load(r#"{"mutate": {"commands": [{"tests": [], "run": ["x"], "cwd": "./svc"}]}}"#).is_ok());
    }

    #[test]
    fn lists_extend_the_defaults_unless_told_not_to() {
        let c = load(r#"{"exclude": ["gen/**"]}"#).unwrap();
        assert!(c.exclude.contains(&"gen/**".to_owned()) && c.exclude.contains(&"docs/**".to_owned()));
        let r = load(r#"{"exclude": ["!defaults", "gen/**"], "tests": ["!defaults"]}"#).unwrap();
        assert_eq!(r.exclude, vec!["gen/**".to_owned()]);
        assert!(r.tests.is_empty());
        // Only the first item replaces: later it is just a path.
        let late = load(r#"{"tooling": ["ops/**", "!defaults"]}"#).unwrap();
        assert!(late.tooling.contains(&"bin/**".to_owned()) && late.tooling.contains(&"!defaults".to_owned()));
    }

    #[test]
    fn a_check_no_check_has_is_refused_and_false_switches_one_off() {
        assert!(refused(r#"{"checks": {"nope": {}}}"#).contains("checks.nope: unknown check"));
        assert!(refused(r#"{"checks": {"parse": 1}}"#).contains("checks.parse: must be false, true or an object"));
        assert!(
            refused(r#"{"checks": {"parse": {"exclude": [1]}}}"#).contains("checks.parse.exclude[0]: must be a string")
        );
        assert_eq!(load(r#"{"checks": {"parse": false}}"#).unwrap().check("parse"), CheckSetting::Off);
    }

    #[test]
    fn a_check_on_has_its_exclude_split_out_and_its_settings_validated() {
        let on = |exclude: &[&str]| CheckSetting::On { exclude: owned(exclude), settings: Map::new() };
        assert_eq!(load(r#"{"checks": {"parse": true}}"#).unwrap().check("parse"), on(&[]));
        assert_eq!(load(r#"{"checks": {"parse": {"exclude": ["gen/**"]}}}"#).unwrap().check("parse"), on(&["gen/**"]));
        assert!(refused(r#"{"checks": {"parse": {"bogus": 1}}}"#).contains("checks.parse.bogus"));
    }
}
