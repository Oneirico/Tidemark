//! One run: load the config, read the files once, run every enabled check,
//! apply the in-line waivers and the tooling downgrade, and hand back findings.
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use crate::checks::context::{Ctx, SourceFile};
use crate::checks::finding::{Finding, Scope};
use crate::checks::glob::matches_any;
use crate::checks::{self, Check, Output};
use crate::engine::Error;
use crate::engine::config::{CheckSetting, Config, load_config};
use crate::engine::files;
use crate::engine::sarif::import_sarif;
use crate::engine::waivers::apply_waivers;

#[derive(Clone, Debug, Default)]
pub struct RunOptions {
    /// `--only`: these checks and no others.
    pub only: Option<Vec<String>>,
    /// `--import`: SARIF files.
    pub imports: Vec<PathBuf>,
}

pub struct RunResult {
    pub config: Config,
    pub files: usize,
    pub findings: Vec<Finding>,
    pub waived: BTreeMap<String, u32>,
    /// Check ids that ran, `sarif:<driver>` for imports, and always `waivers`.
    pub ran: Vec<String>,
    /// `check|file|key` → value.
    pub floors: BTreeMap<String, u64>,
}

/// Run every enabled check over `root`.
pub fn run_checks(root: &Path, options: &RunOptions) -> Result<RunResult, Error> {
    let config = load_config(root)?;
    let collected = files::collect(root, &config)?;
    let files = collected.files;
    let by_rel: HashMap<&str, &SourceFile> = files.iter().map(|f| (f.rel.as_str(), f)).collect();
    let ctx = Ctx { root, files: &files, others: &collected.others, own_domains: &config.own_domains };
    let mut findings = Vec::new();
    let mut floors = BTreeMap::new();
    let mut ran = Vec::new();
    for check in checks::all().iter().copied() {
        if options.only.as_ref().is_some_and(|only| !only.iter().any(|id| id == check.id())) {
            continue;
        }
        let CheckSetting::On { exclude, settings } = config.check(check.id()) else { continue };
        ran.push(check.id().to_owned());
        let out = check.run(&ctx, &settings);
        collect(check, out, &exclude, &by_rel, &mut findings, &mut floors);
    }
    if !options.imports.is_empty() {
        let read = import_sarif(root, &options.imports, &config)?;
        for f in read.findings {
            findings.push(downgrade_imported(f, &config));
        }
        ran.extend(read.drivers);
    }
    let waived = apply_waivers(root, findings, &files);
    // The engine's own rule: always runs, so its baseline entries are always judged.
    ran.push("waivers".to_owned());
    Ok(RunResult { files: files.len(), config, findings: waived.kept, waived: waived.waived, ran, floors })
}

/// One check's output, sorted into findings and floors: its `exclude` applied,
/// each finding scoped by its file and downgraded one step in tooling.
fn collect(
    check: &dyn Check,
    out: Vec<Output>,
    exclude: &[String],
    by_rel: &HashMap<&str, &SourceFile>,
    findings: &mut Vec<Finding>,
    floors: &mut BTreeMap<String, u64>,
) {
    // Every check takes `exclude`: paths this repository has decided the check
    // does not govern (a test suite's own fixtures of the thing being tested).
    let excluded = |file: &str| !exclude.is_empty() && matches_any(file, exclude);
    for o in out {
        match o {
            Output::Floor { file, key, value } => {
                if !excluded(&file) {
                    floors.insert(format!("{}|{file}|{key}", check.id()), value);
                }
            }
            Output::Finding(mut f) => {
                if excluded(&f.file) {
                    continue;
                }
                if f.check.is_empty() {
                    check.id().clone_into(&mut f.check);
                }
                if let Some(file) = by_rel.get(f.file.as_str()) {
                    f.scope = file.scope;
                }
                if f.scope == Scope::Tooling {
                    f.severity = f.severity.down();
                }
                findings.push(f);
            }
        }
    }
}

/// Tooling paths drop one severity, as for Tidemark's own findings — except a
/// secret, which leaks the same from a dev script as from the product.
fn downgrade_imported(mut f: Finding, config: &Config) -> Finding {
    let tooling = matches_any(&f.file, &config.tooling);
    f.scope = if tooling { Scope::Tooling } else { Scope::Runtime };
    if tooling && !f.no_accept {
        f.severity = f.severity.down();
    }
    f
}

/// Per rule (`check/rule`): findings left, findings waived, and the waiver rate.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RuleRate {
    pub findings: u32,
    pub waived: u32,
    /// Rounded to three places; 0 when nothing was waived.
    pub waiver_rate: f64,
}

/// A rule whose rate passes ~10 % is likely wrong, not the code (ADR-0001 §5).
pub fn waiver_rates(findings: &[Finding], waived: &BTreeMap<String, u32>) -> BTreeMap<String, RuleRate> {
    let mut rows: BTreeMap<String, RuleRate> = BTreeMap::new();
    for f in findings {
        rows.entry(format!("{}/{}", f.check, f.rule)).or_default().findings += 1;
    }
    for (id, n) in waived {
        rows.entry(id.clone()).or_default().waived = *n;
    }
    for r in rows.values_mut() {
        if r.waived > 0 {
            let rate = f64::from(r.waived) / (f64::from(r.waived) + f64::from(r.findings));
            r.waiver_rate = (rate * 1000.0).round() / 1000.0;
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checks::finding::Severity;

    #[test]
    fn waiver_rate_counts_left_and_waived() {
        let fs = vec![Finding::new("a", "r", Severity::Low, "x.js", 1, "k", "m"); 2];
        let waived = BTreeMap::from([("a/r".to_owned(), 1), ("b/s".to_owned(), 3)]);
        let rows = waiver_rates(&fs, &waived);
        assert_eq!(rows["a/r"], RuleRate { findings: 2, waived: 1, waiver_rate: 0.333 });
        assert_eq!(rows["b/s"], RuleRate { findings: 0, waived: 3, waiver_rate: 1.0 });
    }

    #[test]
    fn imported_secret_keeps_its_severity_in_tooling() {
        let config = Config {
            own_domains: Vec::new(),
            exclude: Vec::new(),
            tests: Vec::new(),
            tooling: vec!["scripts/**".to_owned()],
            checks: BTreeMap::new(),
            sarif: BTreeMap::new(),
            mutate: serde_json::Value::Null,
        };
        let mut secret = Finding::new("sarif:x", "s", Severity::High, "scripts/a.sh", 1, "k", "m");
        secret.no_accept = true;
        // The glob module is another agent's: assert only what holds whatever it matches.
        let got = downgrade_imported(secret, &config);
        assert_eq!(got.severity, Severity::High);
    }
}
