//! Any tool's findings, ratcheted (#23). Almost every analyser speaks SARIF
//! 2.1.0 — Semgrep, CodeQL, gitleaks, osv-scanner, Trivy, Bandit, ruff. Read
//! its results as Tidemark findings and the same baseline puts a mark on them:
//! a repository can adopt a tool the day it reports 400 things.
//!
//!   check    `sarif:<driver name>` (lower-cased), so each tool has its own
//!            baseline entries and a run that does not import it leaves them alone;
//!   rule     the result's ruleId;
//!   key      the result's partialFingerprints when it has them, else the text
//!            of the flagged source line, never its line number;
//!   severity the config's, else the rule's `security-severity` (CVSS-like),
//!            else `level` (error → high, warning → medium, note → low).
//!
//! What SARIF makes optional (a location, a line, a level, the results) is read
//! as the spec's default. What it requires, or a value outside its enumeration,
//! is an error: a guessed driver name would share another tool's entries.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::checks::finding::{Finding, Severity};
use crate::engine::Error;
use crate::engine::config::{Config, SarifSettings};
use crate::engine::glob::matches_any;

pub struct Imported {
    pub findings: Vec<Finding>,
    /// `sarif:<driver>` of every run read, even one with no results.
    pub drivers: Vec<String>,
}

// Tools whose findings must not be recorded wholesale by `--accept-new`: a
// baselined secret is still a leaked secret. Cleared by removal or a waiver.
const SECRET_SCANNERS: [&str; 3] = ["gitleaks", "trufflehog", "detect-secrets"];

/// Read each `--import` file as findings relative to `root`.
pub fn import_sarif(root: &Path, paths: &[PathBuf], config: &Config) -> Result<Imported, Error> {
    let root = std::path::absolute(root).map_err(|e| Error::Io(format!("{}: {e}", root.display())))?;
    let mut out = Imported { findings: Vec::new(), drivers: Vec::new() };
    let mut lines = BTreeMap::new();
    for p in paths {
        let fail = |m: String| Error::Sarif(format!("--import {}: {m}", p.display()));
        let text = std::fs::read_to_string(p).map_err(|e| fail(e.to_string()))?;
        let doc: Value = serde_json::from_str(&text).map_err(|e| fail(e.to_string()))?;
        let runs = match (doc.get("version").and_then(Value::as_str), doc.get("runs").and_then(Value::as_array)) {
            (Some("2.1.0"), Some(runs)) => runs,
            _ => return Err(fail("not a SARIF 2.1.0 log".to_owned())),
        };
        for (i, run) in runs.iter().enumerate() {
            let driver = driver_of(run).ok_or_else(|| fail(format!("run {i} has no tool.driver.name")))?;
            let default = SarifSettings::default();
            let settings = config.sarif.get(&driver).unwrap_or(&default);
            let findings = read::run(&root, run, &driver, settings, &mut lines).map_err(|m| fail(format!("run {i}: {m}")))?;
            out.findings.extend(findings.into_iter().filter(|f| !matches_any(&f.file, &settings.exclude)));
            let check = format!("sarif:{driver}");
            if !out.drivers.contains(&check) { out.drivers.push(check); }
        }
    }
    Ok(out)
}

/// The driver's name, lower-cased, each run of whitespace one `-`.
fn driver_of(run: &Value) -> Option<String> {
    let name = run.pointer("/tool/driver/name")?.as_str()?;
    let joined = name.split_whitespace().collect::<Vec<_>>().join("-").to_lowercase();
    Some(joined).filter(|n| !n.is_empty())
}

/// Semgrep prefixes a local rule's id with the path of its config directory
/// (`home.ci.work.rules.semgrep.tidemark.x`), so the same rule has a different
/// id on every machine — and a different baseline key. Tidemark's own pack is
/// cut back to its `tidemark.` id wherever it was run from.
fn stable_rule_id(id: &str) -> &str {
    match id.rfind("tidemark.") {
        Some(at) if at > 0 && id.get(..at).is_some_and(|head| head.ends_with('.')) => id.get(at..).unwrap_or(id),
        _ => id,
    }
}

fn text_of(v: &Value, pointer: &str) -> Option<String> { v.pointer(pointer).and_then(Value::as_str).map(str::to_owned) }

/// One run's results.
mod read {
    use super::{Finding, Path, SECRET_SCANNERS, SarifSettings, Severity, Value, stable_rule_id, text_of};
    use std::collections::BTreeMap;

    pub(super) type Lines = BTreeMap<String, Vec<String>>;

    pub(super) fn run(root: &Path, run: &Value, driver: &str, settings: &SarifSettings, lines: &mut Lines) -> Result<Vec<Finding>, String> {
        let rules = rule_index(run);
        let bases = run.get("originalUriBaseIds");
        let no_accept = settings.no_accept.unwrap_or_else(|| SECRET_SCANNERS.iter().any(|s| driver.contains(s)));
        let mut out = Vec::new();
        for (i, r) in run.get("results").and_then(Value::as_array).into_iter().flatten().enumerate() {
            let at = |m: String| format!("result {i}: {m}");
            let raw = raw_rule_id(r, run);
            let rule_id = stable_rule_id(&raw);
            let rule = rules.get(raw.as_str()).or_else(|| rules.get(rule_id)).copied();
            let (file, line) = super::paths::location_of(root, r, bases).map_err(at)?;
            let severity = severity_of(r, rule, rule_id, settings).map_err(at)?;
            let key = key_of(root, r, &file, line, lines).map_err(at)?;
            let message = text_of(r, "/message/text").or_else(|| rule.and_then(|x| text_of(x, "/shortDescription/text"))).unwrap_or_else(|| rule_id.to_owned());
            let message: String = message.lines().next().unwrap_or("").chars().take(300).collect();
            let mut f = Finding::new(&format!("sarif:{driver}"), rule_id, severity, &file, line, &key, &message);
            f.no_accept = no_accept;
            out.push(f);
        }
        Ok(out)
    }

    /// Rules by id and by stable id, from the driver and every extension.
    fn rule_index(run: &Value) -> BTreeMap<String, &Value> {
        let extensions = run.pointer("/tool/extensions").and_then(Value::as_array).into_iter().flatten();
        let lists = std::iter::once(run.pointer("/tool/driver/rules")).chain(extensions.map(|e| e.get("rules")));
        let mut rules = BTreeMap::new();
        for r in lists.flatten().filter_map(Value::as_array).flatten() {
            if let Some(id) = r.get("id").and_then(Value::as_str) {
                rules.insert(id.to_owned(), r);
                rules.insert(stable_rule_id(id).to_owned(), r);
            }
        }
        rules
    }

    /// `ruleId`, else the rule reference's id, else the driver rule its index names.
    fn raw_rule_id(r: &Value, run: &Value) -> String {
        let index = r.get("ruleIndex").or_else(|| r.pointer("/rule/index")).and_then(Value::as_u64);
        text_of(r, "/ruleId")
            .or_else(|| text_of(r, "/rule/id"))
            .or_else(|| index.and_then(|i| text_of(run, &format!("/tool/driver/rules/{i}/id"))))
            .unwrap_or_else(|| "result".to_owned())
    }

    fn severity_of(r: &Value, rule: Option<&Value>, rule_id: &str, settings: &SarifSettings) -> Result<Severity, String> {
        if let Some(s) = settings.severity.get(rule_id) {
            return Ok(*s);
        }
        let cvss = rule.and_then(|x| x.pointer("/properties/security-severity")).or_else(|| r.pointer("/properties/security-severity"));
        if let Some(s) = cvss.and_then(from_security_severity) {
            return Ok(s);
        }
        // SARIF's default level is `warning`; `null` is read as not given.
        let level = r.get("level").filter(|l| !l.is_null());
        match level.or_else(|| rule.and_then(|x| x.pointer("/defaultConfiguration/level")).filter(|l| !l.is_null())) {
            None => Ok(Severity::Medium),
            Some(level) => match level.as_str() {
                Some("error") => Ok(Severity::High),
                Some("warning") => Ok(Severity::Medium),
                Some("note" | "none") => Ok(Severity::Low),
                _ => Err(format!("level {level} is not one of error, warning, note, none")),
            },
        }
    }

    fn from_security_severity(v: &Value) -> Option<Severity> {
        let n = match v {
            Value::String(s) => s.trim().parse::<f64>().ok()?,
            other => other.as_f64()?,
        };
        n.is_finite().then_some(if n >= 7.0 { Severity::High } else if n >= 4.0 { Severity::Medium } else { Severity::Low })
    }

    /// The fingerprint when there is one, else the flagged line's text, else the message.
    fn key_of(root: &Path, r: &Value, file: &str, line: u32, lines: &mut Lines) -> Result<String, String> {
        if let Some(fps) = r.get("partialFingerprints") {
            let fps = fps.as_object().ok_or("partialFingerprints is not an object")?;
            if let Some((name, v)) = fps.iter().min_by(|a, b| a.0.cmp(b.0)) {
                return v.as_str().map(str::to_owned).ok_or_else(|| format!("partialFingerprints.{name} is not a string"));
            }
        }
        let text = source_line(root, file, line, lines);
        Ok(if text.is_empty() { text_of(r, "/message/text").unwrap_or_default().chars().take(160).collect() } else { text })
    }

    /// The flagged line, trimmed, its whitespace collapsed. Never read from
    /// outside the root: a key is written into the repository's baseline.
    fn source_line(root: &Path, rel: &str, line: u32, lines: &mut Lines) -> String {
        if line == 0 || rel == ".." || rel.starts_with("../") || Path::new(rel).is_absolute() {
            return String::new();
        }
        let text = lines.entry(rel.to_owned()).or_insert_with(|| {
            std::fs::read(root.join(rel)).map(|b| String::from_utf8_lossy(&b).split('\n').map(str::to_owned).collect()).unwrap_or_default()
        });
        let at = usize::try_from(line - 1).unwrap_or(usize::MAX);
        let flagged = text.get(at).map(String::as_str).unwrap_or("");
        flagged.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(160).collect()
    }
}

/// Where a result points, as a path relative to the root with forward slashes.
mod paths {
    use super::{Path, PathBuf, Value};
    use std::path::Component;

    /// The first location's file (through the run's uriBaseIds) and line; a
    /// result about no file (a repository setting) is `(no file)`, line 0.
    pub(super) fn location_of(root: &Path, r: &Value, bases: Option<&Value>) -> Result<(String, u32), String> {
        let loc = r.pointer("/locations/0/physicalLocation");
        let art = loc.and_then(|l| l.get("artifactLocation"));
        let line = loc.and_then(|l| l.pointer("/region/startLine")).and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok()).unwrap_or(0);
        let Some(uri) = art.and_then(|a| a.get("uri")).and_then(Value::as_str).filter(|u| !u.is_empty()) else {
            return Ok(("(no file)".to_owned(), line));
        };
        // An undefined uriBaseId (CodeQL's `%SRCROOT%` often is) means the root.
        let base_uri = art.and_then(|a| a.get("uriBaseId")).and_then(Value::as_str).and_then(|id| bases?.get(id)?.get("uri")?.as_str());
        let base = match base_uri {
            Some(b) => root.join(uri_path(b)?),
            None => root.to_path_buf(),
        };
        Ok((relative(root, &base.join(uri_path(uri)?)), line))
    }

    /// A `file:` URI's path, or a relative reference's, percent-decoded.
    pub(super) fn uri_path(uri: &str) -> Result<PathBuf, String> {
        let Some(rest) = uri.strip_prefix("file:") else { return decode(uri).map(PathBuf::from) };
        let rest = rest.split(['?', '#']).next().unwrap_or(rest);
        let path = match rest.strip_prefix("//") {
            Some(authority) => {
                let at = authority.find('/').unwrap_or(authority.len());
                let host = authority.get(..at).unwrap_or("");
                if !host.is_empty() && host != "localhost" {
                    return Err(format!("{uri}: a file URI on another host"));
                }
                authority.get(at..).unwrap_or("")
            }
            None => rest,
        };
        decode(path).map(PathBuf::from)
    }

    fn decode(s: &str) -> Result<String, String> {
        let mut out = Vec::with_capacity(s.len());
        let mut bytes = s.bytes();
        while let Some(b) = bytes.next() {
            if b != b'%' {
                out.push(b);
                continue;
            }
            let hex = |c: Option<u8>| c.and_then(|c| char::from(c).to_digit(16));
            match (hex(bytes.next()), hex(bytes.next())) {
                (Some(h), Some(l)) => out.push(u8::try_from(h * 16 + l).unwrap_or(b'?')),
                _ => return Err(format!("{s}: a malformed percent-escape")),
            }
        }
        String::from_utf8(out).map_err(|_| format!("{s}: percent-escapes that are not UTF-8"))
    }

    /// `path` from `root`, both absolute, by their components: `..` is taken
    /// lexically, as a URI means it, not through symlinks.
    pub(super) fn relative(root: &Path, path: &Path) -> String {
        let (r, p) = (normalize(root), normalize(path));
        let common = r.iter().zip(&p).take_while(|(a, b)| a == b).count();
        let ups = std::iter::repeat_n("..".to_owned(), r.len().saturating_sub(common));
        let down = p.iter().skip(common).map(|c| c.as_os_str().to_string_lossy().into_owned());
        ups.chain(down).collect::<Vec<_>>().join("/")
    }

    fn normalize(p: &Path) -> Vec<Component<'_>> {
        let mut out: Vec<Component<'_>> = Vec::new();
        for c in p.components() {
            match c {
                Component::CurDir => {}
                Component::ParentDir if matches!(out.last(), Some(Component::Normal(_))) => {
                    out.pop();
                }
                Component::ParentDir if matches!(out.last(), Some(Component::RootDir)) => {}
                other => out.push(other),
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    struct Tmp(PathBuf);
    impl Tmp {
        fn new(files: &[(&str, &str)]) -> Tmp {
            static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!("tidemark-sarif-{}-{n}", std::process::id()));
            for (rel, text) in files {
                let path = dir.join(rel);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(path, text).unwrap();
            }
            std::fs::create_dir_all(&dir).unwrap();
            Tmp(std::path::absolute(dir).unwrap())
        }
        fn log(&self, name: &str, doc: &Value) -> PathBuf {
            let path = self.0.join(name);
            std::fs::write(&path, doc.to_string()).unwrap();
            path
        }
        fn import(&self, doc: &Value, config: &Config) -> Result<Imported, Error> { import_sarif(&self.0, &[self.log("in.sarif", doc)], config) }
        fn findings(&self, doc: &Value) -> Vec<Finding> { self.import(doc, &config(BTreeMap::new())).unwrap().findings }
    }
    impl Drop for Tmp {
        fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
    }

    fn config(sarif: BTreeMap<String, SarifSettings>) -> Config { Config { own_domains: vec![], exclude: vec![], tests: vec![], tooling: vec![], checks: BTreeMap::new(), sarif, mutate: Value::Null } }

    fn result(rule: &str, uri: &str, line: u32) -> Value {
        json!({ "ruleId": rule, "level": "warning", "message": { "text": format!("{rule} here") },
            "locations": [{ "physicalLocation": { "artifactLocation": { "uri": uri }, "region": { "startLine": line } } }] })
    }

    fn log(driver: &str, results: Vec<Value>, rules: Value) -> Value { json!({ "version": "2.1.0", "runs": [{ "tool": { "driver": { "name": driver, "rules": rules } }, "results": results }] }) }

    fn with(mut r: Value, extra: Value) -> Value { r.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone()); r }

    #[test]
    fn a_tools_results_become_findings_of_its_own_check_keyed_by_fingerprint() {
        let tmp = Tmp::new(&[("src/a.py", "eval(x)\nexec(y)\n")]);
        let fp = with(result("python.eval", "src/a.py", 1), json!({ "partialFingerprints": { "z": "late", "matchBasedId": "abc" } }));
        let fs = tmp.findings(&log("Semgrep  OSS", vec![fp, result("python.exec", "src/a.py", 2)], json!([])));
        let got: Vec<_> = fs.iter().map(|f| (f.check.as_str(), f.rule.as_str(), f.file.as_str(), f.line, f.key.as_str())).collect();
        assert_eq!(got, [("sarif:semgrep-oss", "python.eval", "src/a.py", 1, "abc"), ("sarif:semgrep-oss", "python.exec", "src/a.py", 2, "exec(y)")]);
        assert_eq!(fs[0].message, "python.eval here");
        assert!(!fs[0].no_accept);
    }

    #[test]
    fn without_fingerprints_the_key_is_the_flagged_line_so_moving_it_is_not_new() {
        let tmp = Tmp::new(&[("a.py", "x = 1\n\n\n   eval(x)\t  # here\r\n")]);
        let moved = tmp.findings(&log("bandit", vec![result("B307", "a.py", 4)], json!([])));
        assert_eq!(moved[0].key, "eval(x) # here");
        let other = tmp.findings(&log("bandit", vec![result("B307", "a.py", 1)], json!([])));
        assert_ne!(other[0].key, moved[0].key, "another line is another key");
        let gone = tmp.findings(&log("bandit", vec![result("B307", "missing.py", 3)], json!([])));
        assert_eq!(gone[0].key, "B307 here", "no source line: the message");
    }

    #[test]
    fn severity_is_the_configs_then_security_severity_then_level() {
        let tmp = Tmp::new(&[]);
        let rules = json!([{ "id": "GHSA-crit", "properties": { "security-severity": "9.8" } },
            { "id": "GHSA-mid", "properties": { "security-severity": 5 } }, { "id": "N", "defaultConfiguration": { "level": "note" } }]);
        let mut bare = result("plain", "x", 1);
        bare.as_object_mut().unwrap().remove("level");
        let doc = log("osv-scanner", vec![result("GHSA-crit", "x", 1), result("GHSA-low", "x", 1), result("GHSA-mid", "x", 1),
            with(result("E", "x", 1), json!({ "level": "error" })), with(result("N", "x", 1), json!({ "level": null })), bare], rules);
        let settings = SarifSettings { severity: BTreeMap::from([("GHSA-low".to_owned(), Severity::Low)]), ..SarifSettings::default() };
        let fs = tmp.import(&doc, &config(BTreeMap::from([("osv-scanner".to_owned(), settings)]))).unwrap().findings;
        let got: Vec<_> = fs.iter().map(|f| f.severity).collect();
        use Severity::*;
        assert_eq!(got, [High, Low, Medium, High, Low, Medium]);
    }

    #[test]
    fn a_level_outside_sarifs_enumeration_is_an_error() {
        let tmp = Tmp::new(&[]);
        let doc = log("t", vec![with(result("r", "x", 1), json!({ "level": "fatal" }))], json!([]));
        let Err(Error::Sarif(m)) = tmp.import(&doc, &config(BTreeMap::new())) else { panic!("an error") };
        assert!(m.contains("in.sarif") && m.contains("fatal"), "{m}");
    }

    #[test]
    fn a_secret_scanners_findings_may_not_be_accepted_wholesale_unless_configured() {
        let tmp = Tmp::new(&[]);
        let doc = |d: &str| log(d, vec![result("aws", "a.ts", 1)], json!([]));
        assert!(tmp.findings(&doc("Gitleaks"))[0].no_accept);
        assert!(tmp.findings(&doc("trufflehog"))[0].no_accept);
        assert!(!tmp.findings(&doc("semgrep"))[0].no_accept);
        let off = SarifSettings { no_accept: Some(false), ..SarifSettings::default() };
        let fs = tmp.import(&doc("gitleaks"), &config(BTreeMap::from([("gitleaks".to_owned(), off)]))).unwrap().findings;
        assert!(!fs[0].no_accept);
    }

    #[test]
    fn a_non_sarif_or_unreadable_import_is_an_error_naming_the_file() {
        let tmp = Tmp::new(&[]);
        let bad = tmp.log("bad.sarif", &json!({ "version": "1.0" }));
        let Err(Error::Sarif(m)) = import_sarif(&tmp.0, std::slice::from_ref(&bad), &config(BTreeMap::new())) else { panic!("an error") };
        assert_eq!(m, format!("--import {}: not a SARIF 2.1.0 log", bad.display()));
        let missing = tmp.0.join("missing.sarif");
        let Err(Error::Sarif(m)) = import_sarif(&tmp.0, &[missing], &config(BTreeMap::new())) else { panic!("an error") };
        assert!(m.contains("missing.sarif"), "{m}");
        let nameless = json!({ "version": "2.1.0", "runs": [{ "tool": { "driver": {} }, "results": [] }] });
        let Err(Error::Sarif(m)) = tmp.import(&nameless, &config(BTreeMap::new())) else { panic!("an error") };
        assert!(m.contains("tool.driver.name"), "{m}");
    }

    #[test]
    fn tidemarks_semgrep_pack_keeps_one_rule_id_wherever_it_ran_from() {
        assert_eq!(stable_rule_id("home.ci.work.rules.semgrep.tidemark.ssrf-user-url-js"), "tidemark.ssrf-user-url-js");
        assert_eq!(stable_rule_id("tidemark.x"), "tidemark.x");
        assert_eq!(stable_rule_id("a.mytidemark.x"), "a.mytidemark.x", "only a whole `tidemark.` segment");
        let tmp = Tmp::new(&[]);
        let rules = json!([{ "id": "home.ci.work.rules.semgrep.tidemark.ssrf", "properties": { "security-severity": "8.1" } }]);
        let fs = tmp.findings(&log("Semgrep OSS", vec![result("home.ci.work.rules.semgrep.tidemark.ssrf", "a", 1), result("tmp.x.tidemark.ssrf", "b", 1)], rules));
        assert_eq!(fs.iter().map(|f| (f.rule.as_str(), f.severity)).collect::<Vec<_>>(), [("tidemark.ssrf", Severity::High), ("tidemark.ssrf", Severity::High)]);
    }

    #[test]
    fn a_scorecard_log_imports_one_finding_per_failing_check() {
        let tmp = Tmp::new(&[(".github/workflows/ci.yml", "permissions: write-all\n")]);
        let rules = json!([{ "id": "TokenPermissionsID", "defaultConfiguration": { "level": "error" }, "properties": { "security-severity": "7.5" } },
            { "id": "PinnedDependenciesID", "defaultConfiguration": { "level": "warning" } }]);
        let mut a = result("TokenPermissionsID", ".github/workflows/ci.yml", 1);
        a.as_object_mut().unwrap().remove("level");
        let b = json!({ "ruleId": "PinnedDependenciesID", "message": { "text": "score is 3\nmore" }, "locations": [] });
        let fs = tmp.findings(&log("Scorecard", vec![a, b], rules));
        let got: Vec<_> = fs.iter().map(|f| (f.rule.as_str(), f.severity, f.file.as_str(), f.line)).collect();
        assert_eq!(got, [("TokenPermissionsID", Severity::High, ".github/workflows/ci.yml", 1), ("PinnedDependenciesID", Severity::Medium, "(no file)", 0)]);
        assert_eq!((fs[1].key.as_str(), fs[1].message.as_str()), ("score is 3\nmore", "score is 3"));
    }

    #[test]
    fn jscpds_clones_are_relative_to_its_srcroot_and_keyed_by_content_hash() {
        let tmp = Tmp::new(&[("src/a.ts", "export function a() {}\n")]);
        let doc = json!({ "version": "2.1.0", "runs": [{ "tool": { "driver": { "name": "jscpd" } },
            "originalUriBaseIds": { "%SRCROOT%": { "uri": format!("file://{}/", tmp.0.display()) } },
            "results": [{ "ruleId": "jscpd/duplicate-code", "message": { "text": "dup" }, "partialFingerprints": { "jscpdCloneHash/v1": "9f2c" },
                "locations": [{ "physicalLocation": { "artifactLocation": { "uri": "src/a.ts", "uriBaseId": "%SRCROOT%" }, "region": { "startLine": 4 } } }] }] }] });
        let f = &tmp.findings(&doc)[0];
        assert_eq!((f.rule.as_str(), f.file.as_str(), f.line, f.key.as_str()), ("jscpd/duplicate-code", "src/a.ts", 4, "9f2c"));
    }

    #[test]
    fn paths_are_decoded_and_made_relative_to_the_root() {
        let tmp = Tmp::new(&[]);
        let root = tmp.0.display().to_string();
        let file = |uri: &str| tmp.findings(&log("t", vec![result("r", uri, 1)], json!([])))[0].file.clone();
        assert_eq!(file("src/a%20b.ts"), "src/a b.ts");
        assert_eq!(file("./src/../src/c.ts"), "src/c.ts");
        assert_eq!(file(&format!("file://{root}/src/d.ts")), "src/d.ts");
        assert_eq!(file(&format!("file://localhost{root}/e%C3%A9.ts")), "eé.ts");
        assert_eq!(file(&format!("{root}/f.ts")), "f.ts");
        assert_eq!(file("../outside.ts"), "../outside.ts");
        let mut undefined_base = result("r", "g.ts", 1);
        undefined_base["locations"][0]["physicalLocation"]["artifactLocation"]["uriBaseId"] = json!("%SRCROOT%");
        assert_eq!(tmp.findings(&log("t", vec![undefined_base], json!([])))[0].file, "g.ts", "an undefined base is the root");
        for bad in ["a%zz.ts", "a%c3.ts", "file://elsewhere/x.ts"] {
            assert!(tmp.import(&log("t", vec![result("r", bad, 1)], json!([])), &config(BTreeMap::new())).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_key_is_never_read_from_outside_the_root() {
        assert_eq!(Tmp::new(&[]).findings(&log("t", vec![result("r", "../../../../../../etc/hosts", 1)], json!([])))[0].key, "r here");
    }

    #[test]
    fn drivers_lists_every_run_read_even_one_without_results() {
        let tmp = Tmp::new(&[]);
        let doc = json!({ "version": "2.1.0", "runs": [{ "tool": { "driver": { "name": "Trivy" } } },
            { "tool": { "driver": { "name": "ruff" } }, "results": [result("E1", "a.py", 1)] }, { "tool": { "driver": { "name": "trivy" } }, "results": [] }] });
        let imported = tmp.import(&doc, &config(BTreeMap::new())).unwrap();
        assert_eq!(imported.drivers, ["sarif:trivy", "sarif:ruff"]);
        assert_eq!(imported.findings.len(), 1);
    }

    #[test]
    fn a_long_message_is_cut_to_its_first_line_and_300_characters() {
        let tmp = Tmp::new(&[]);
        let r = with(result("r", "a", 0), json!({ "message": { "text": format!("{}\nsecond", "x".repeat(400)) } }));
        let f = &tmp.findings(&log("t", vec![r], json!([])))[0];
        assert_eq!((f.message.len(), f.key.len()), (300, 160));
    }

    #[test]
    #[ignore = "needs glob (integration)"]
    fn a_drivers_exclude_drops_its_findings_and_not_another_drivers() {
        let tmp = Tmp::new(&[]);
        let settings = SarifSettings { exclude: vec!["vendor/**".to_owned()], ..SarifSettings::default() };
        let cfg = config(BTreeMap::from([("osv-scanner".to_owned(), settings)]));
        let doc = log("osv-scanner", vec![result("A", "package-lock.json", 1), result("B", "vendor/x/package-lock.json", 1)], json!([]));
        assert_eq!(tmp.import(&doc, &cfg).unwrap().findings.iter().map(|f| f.rule.as_str()).collect::<Vec<_>>(), ["A"]);
        let other = log("trivy", vec![result("B", "vendor/x/package-lock.json", 1)], json!([]));
        let imported = tmp.import(&other, &cfg).unwrap();
        assert_eq!((imported.findings.len(), imported.drivers.len()), (1, 1));
    }
}
