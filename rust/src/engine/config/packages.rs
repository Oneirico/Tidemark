//! Monorepos (#42): a package's own `.tidemark/config.json`, beneath a folder
//! the root config lists in `packages`. It sets checks for the files under
//! its folder and inherits the rest from the package above it, else the root.
//!
//! Only a check that reads one file at a time and carries nothing between
//! files (`Check::by_chunk`) may be set per package: such a check run over a
//! package's files and then the rest says what one run over all of them
//! would, so splitting the run by package changes nothing but the settings.
//! A check that reads across files (cycles, duplication) is the root's.
//!
//! Findings, keys and the baseline are untouched: paths stay relative to the
//! repository's root, and there is still one baseline. Without `packages`
//! nothing here runs.
use std::collections::BTreeMap;
use std::ops::Range;
use std::path::Path;

use serde_json::{Map, Value};

use super::{CONFIG_DIR, CONFIG_FILE, CheckSetting, Config, report_only, strings};
use crate::checks::Output;
use crate::checks::glob::matches_any;
use crate::engine::Error;
use crate::engine::files::walked;

/// The root's settings no package may set: they decide what is read at all,
/// or are read by a command over the whole repository.
const ROOT_ONLY: &[&str] = &[
    "ownDomains",
    "exclude",
    "tests",
    "tooling",
    "sarif",
    "mutate",
    "documents",
    "coverage",
    "impact",
    "packages",
    "baseline",
];

/// A package's folder and its checks: every check its config or one above it
/// names, already inherited and validated.
#[derive(Clone, Debug, PartialEq)]
pub struct Package {
    /// Relative to the repository's root, without a trailing slash.
    pub dir: String,
    pub checks: BTreeMap<String, CheckSetting>,
}

/// Whether repository-relative `rel` is under folder `dir`: `pkg/api` holds
/// `pkg/api/x.js`, not `pkg/api-gateway/x.js`.
pub fn inside(rel: &str, dir: &str) -> bool {
    rel.strip_prefix(dir).is_some_and(|rest| rest.starts_with('/'))
}

impl Config {
    /// The deepest package `rel` is in, if any.
    pub fn package_of(&self, rel: &str) -> Option<&Package> {
        // Sorted by folder, so a package's ancestors come before it.
        self.packages.iter().rev().find(|p| inside(rel, &p.dir))
    }

    /// The setting for check `id` over the file `rel`.
    pub fn check_at(&self, id: &str, rel: &str) -> CheckSetting {
        match self.package_of(rel).and_then(|p| p.checks.get(id)) {
            Some(setting) => setting.clone(),
            None => self.check(id),
        }
    }

    /// Whether check `id` is on for some file: at the root or in a package.
    pub fn on_anywhere(&self, id: &str) -> bool {
        let on = |s: &CheckSetting| matches!(s, CheckSetting::On { .. });
        on(&self.check(id)) || self.packages.iter().any(|p| p.checks.get(id).is_some_and(on))
    }
}

/// Which of a run's files: places in `Ctx::files` and in `Ctx::stylesheets`.
#[derive(Clone, Debug, PartialEq)]
pub struct Reach {
    pub files: Range<usize>,
    pub sheets: Range<usize>,
}

/// A run of consecutive files that share one setting of a check.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub reach: Reach,
    pub exclude: Vec<String>,
    pub settings: Map<String, Value>,
}

impl Part {
    /// Whether the part's `exclude` drops `output`: the engine's, applied
    /// per part, as a package's paths are not the root's.
    pub fn excludes(&self, output: &Output) -> bool {
        let file = match output {
            Output::Finding(f) => &f.file,
            Output::Floor { file, .. } | Output::Measured { file, .. } | Output::Copied { file, .. } => file,
        };
        !self.exclude.is_empty() && matches_any(file, &self.exclude)
    }
}

/// How check `id` runs over `files`, then `sheets` (paths, each sorted), when
/// a package sets it: one part per run of files with one owner, leaving out
/// those it is off for. `None` when no package names the check, which then
/// runs as it always did.
pub fn parts(config: &Config, id: &str, files: &[&str], sheets: &[&str]) -> Option<Vec<Part>> {
    if !config.packages.iter().any(|p| p.checks.contains_key(id)) {
        return None;
    }
    let mut out = runs(config, id, files, |files| Reach { files, sheets: 0..0 });
    out.extend(runs(config, id, sheets, |sheets| Reach { files: 0..0, sheets }));
    Some(out)
}

fn runs(config: &Config, id: &str, files: &[&str], reach: impl Fn(Range<usize>) -> Reach) -> Vec<Part> {
    // A folder's files are consecutive in sorted order, so a package's files
    // are one run, or a few around the nested packages it holds.
    let owner = |i: usize| files.get(i).and_then(|f| config.package_of(f)).map(|p| p.dir.as_str());
    let mut out = Vec::new();
    let mut start = 0;
    for i in 1..=files.len() {
        if i < files.len() && owner(i) == owner(start) {
            continue;
        }
        let setting = match files.get(start) {
            Some(f) => config.check_at(id, f),
            None => CheckSetting::Off,
        };
        if let CheckSetting::On { exclude, settings } = setting {
            out.push(Part { reach: reach(start..i), exclude, settings });
        }
        start = i;
    }
    out
}

/// Read every package config the root's `packages` names. Every problem, in
/// every file, is reported together.
pub(super) fn load_packages(root: &Path, config: &Config, globs: &Value) -> Result<Vec<Package>, Error> {
    let mut errors = Vec::new();
    let dirs = expand(root, &strings(globs, "packages", &mut errors), &mut errors);
    let mut failed = Vec::new();
    if !errors.is_empty() {
        failed.push(report(&format!("{CONFIG_DIR}/{CONFIG_FILE}"), &errors));
    }
    let mut packages: Vec<Package> = Vec::new();
    for dir in dirs {
        let name = format!("{dir}/{CONFIG_DIR}/{CONFIG_FILE}");
        let file = match std::fs::read(root.join(&dir).join(CONFIG_DIR).join(CONFIG_FILE)) {
            Ok(bytes) => serde_json::from_slice::<Value>(&bytes).map_err(|e| e.to_string()),
            Err(e) => Err(e.to_string()),
        };
        let file = match file {
            Ok(file) => file,
            Err(e) => {
                failed.push(format!("{name}: {e}"));
                continue;
            }
        };
        let parent = packages.iter().rev().find(|p| inside(&dir, &p.dir));
        let mut checks = parent.map(|p| p.checks.clone()).unwrap_or_default();
        let inherited = |id: &str| match parent.and_then(|p| p.checks.get(id)) {
            Some(setting) => setting.clone(),
            None => config.check(id),
        };
        let mut errors = Vec::new();
        checks.extend(read_package(&file, &inherited, &mut errors));
        if errors.is_empty() {
            packages.push(Package { dir, checks });
        } else {
            failed.push(report(&name, &errors));
        }
    }
    if failed.is_empty() { Ok(packages) } else { Err(Error::Config(failed.join("\n"))) }
}

fn report(name: &str, errors: &[String]) -> String {
    let lines: Vec<String> = errors.iter().map(|e| format!("  {e}")).collect();
    format!("{name}:\n{}", lines.join("\n"))
}

/// The folders `globs` name that hold a config, sorted, each once. `*` and
/// `?` match within one folder name; `**` is refused, as a package is a
/// folder the root names, not one found at any depth.
fn expand(root: &Path, globs: &[String], errors: &mut Vec<String>) -> Vec<String> {
    let mut out = Vec::new();
    for (i, glob) in globs.iter().enumerate() {
        let at = format!("packages[{i}]");
        let glob = glob.trim_end_matches('/');
        let segments: Vec<&str> = glob.split('/').collect();
        let bad = |s: &&str| s.is_empty() || *s == "." || *s == ".." || s.contains("**") || s.contains('\\');
        if glob.is_empty() || segments.iter().any(bad) {
            errors.push(format!("{at}: must be a folder below the root, without `..` or `**`"));
            continue;
        }
        let found: Vec<String> = folders(root, &segments)
            .into_iter()
            .filter(|dir| root.join(dir).join(CONFIG_DIR).join(CONFIG_FILE).is_file())
            .collect();
        if found.is_empty() {
            // A misspelt folder must not leave a package silently on the root's settings.
            errors.push(format!("{at}: no folder it names holds {CONFIG_DIR}/{CONFIG_FILE}"));
        }
        out.extend(found);
    }
    out.sort();
    out.dedup();
    out
}

/// The folders under `root` that `segments` name, one segment a level.
fn folders(root: &Path, segments: &[&str]) -> Vec<String> {
    let mut dirs = vec![String::new()];
    for segment in segments {
        let mut next = Vec::new();
        for base in &dirs {
            let join = |name: &str| if base.is_empty() { name.to_owned() } else { format!("{base}/{name}") };
            if !segment.contains(['*', '?']) {
                if root.join(join(segment)).is_dir() {
                    next.push(join(segment));
                }
                continue;
            }
            let Ok(entries) = std::fs::read_dir(root.join(base)) else { continue };
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                let dir = entry.file_type().is_ok_and(|t| t.is_dir());
                if dir && walked(&name, &entry.path()) && matches_any(&name, &[(*segment).to_owned()]) {
                    next.push(join(&name));
                }
            }
        }
        dirs = next;
    }
    dirs
}

/// A package config's own checks, each inherited from `inherited` and validated.
fn read_package(
    file: &Value,
    inherited: &dyn Fn(&str) -> CheckSetting,
    errors: &mut Vec<String>,
) -> BTreeMap<String, CheckSetting> {
    let mut out = BTreeMap::new();
    let Some(top) = file.as_object() else {
        errors.push("(root): must be an object".to_owned());
        return out;
    };
    for (key, value) in top {
        match key.as_str() {
            "$schema" if !value.is_string() => errors.push("$schema: must be a string".to_owned()),
            "$schema" => {}
            "checks" => out = package_checks(value, inherited, errors),
            _ if ROOT_ONLY.contains(&key.as_str()) => errors.push(format!("{key}: only the root config sets it")),
            _ => errors.push(format!("{key}: unknown setting")),
        }
    }
    out
}

fn package_checks(
    value: &Value,
    inherited: &dyn Fn(&str) -> CheckSetting,
    errors: &mut Vec<String>,
) -> BTreeMap<String, CheckSetting> {
    let mut out = BTreeMap::new();
    let Some(entries) = value.as_object() else {
        errors.push("checks: must be an object".to_owned());
        return out;
    };
    for (id, setting) in entries {
        let at = format!("checks.{id}");
        let Some(check) = crate::checks::by_id(id) else {
            errors.push(format!("{at}: unknown check"));
            continue;
        };
        if !check.by_chunk() {
            errors.push(format!("{at}: reads across files, so only the root config sets it"));
            continue;
        }
        // What the package inherits: `true` and an object start from it; an
        // object's settings replace the inherited ones by name, and its
        // `exclude` adds to the inherited list.
        let (mut exclude, mut settings) = match inherited(id) {
            CheckSetting::On { exclude, settings } => (exclude, settings),
            CheckSetting::Off => (Vec::new(), Map::new()),
        };
        match setting {
            Value::Bool(false) => {
                out.insert(id.clone(), CheckSetting::Off);
                continue;
            }
            Value::Bool(true) => {}
            Value::Object(fields) => {
                for (name, v) in fields {
                    if name == report_only::MODE || name == report_only::UNTIL {
                        errors.push(format!("{at}.{name}: only the root config sets it"));
                    } else if name == "exclude" {
                        exclude.extend(strings(v, &format!("{at}.exclude"), errors));
                    } else {
                        settings.insert(name.clone(), v.clone());
                    }
                }
            }
            _ => {
                errors.push(format!("{at}: must be false, true or an object"));
                continue;
            }
        }
        match check.validate(&settings) {
            Ok(()) => {
                out.insert(id.clone(), CheckSetting::On { exclude, settings });
            }
            Err(e) => errors.extend(e.lines().map(|line| format!("{at}.{line}"))),
        }
    }
    out
}

#[cfg(test)]
mod tests;
