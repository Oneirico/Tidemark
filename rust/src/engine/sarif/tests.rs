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
    fn import(&self, doc: &Value, config: &Config) -> Result<Imported, Error> {
        import_sarif(&self.0, &[self.log("in.sarif", doc)], config)
    }
    fn findings(&self, doc: &Value) -> Vec<Finding> {
        self.import(doc, &config(BTreeMap::new())).unwrap().findings
    }
    /// The root's path as a `file:` URI's path, as a tool on this system writes
    /// it: `/tmp/x` here, `/C:/Users/x` on Windows (#45).
    fn uri_path(&self) -> String {
        let path = self.0.display().to_string().replace('\\', "/");
        if path.starts_with('/') { path } else { format!("/{path}") }
    }
}
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn config(sarif: BTreeMap<String, SarifSettings>) -> Config {
    Config {
        own_domains: vec![],
        exclude: vec![],
        tests: vec![],
        tooling: vec![],
        enter: vec![],
        checks: BTreeMap::new(),
        sarif,
        mutate: Value::Null,
        documents: crate::checks::documents::Documents::default(),
        coverage: crate::engine::config::CoverageSettings::default(),
        impact: crate::engine::config::ImpactSettings::default(),
        packages: Vec::new(),
        strict: false,
        report_only: BTreeMap::new(),
    }
}

fn result(rule: &str, uri: &str, line: u32) -> Value {
    json!({ "ruleId": rule, "level": "warning", "message": { "text": format!("{rule} here") },
        "locations": [{ "physicalLocation": { "artifactLocation": { "uri": uri }, "region": { "startLine": line } } }] })
}

fn log(driver: &str, results: Vec<Value>, rules: Value) -> Value {
    json!({ "version": "2.1.0", "runs": [{ "tool": { "driver": { "name": driver, "rules": rules } }, "results": results }] })
}

fn with(mut r: Value, extra: Value) -> Value {
    r.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    r
}

#[test]
fn a_tools_results_become_findings_of_its_own_check_keyed_by_fingerprint() {
    let tmp = Tmp::new(&[("src/a.py", "eval(x)\nexec(y)\n")]);
    let fp = with(
        result("python.eval", "src/a.py", 1),
        json!({ "partialFingerprints": { "z": "late", "matchBasedId": "abc" } }),
    );
    let fs = tmp.findings(&log("Semgrep  OSS", vec![fp, result("python.exec", "src/a.py", 2)], json!([])));
    let got: Vec<_> =
        fs.iter().map(|f| (f.check.as_str(), f.rule.as_str(), f.file.as_str(), f.line, f.key.as_str())).collect();
    assert_eq!(
        got,
        [
            ("sarif:semgrep-oss", "python.eval", "src/a.py", 1, "abc"),
            ("sarif:semgrep-oss", "python.exec", "src/a.py", 2, "exec(y)")
        ]
    );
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
    let doc = log(
        "osv-scanner",
        vec![
            result("GHSA-crit", "x", 1),
            result("GHSA-low", "x", 1),
            result("GHSA-mid", "x", 1),
            with(result("E", "x", 1), json!({ "level": "error" })),
            with(result("N", "x", 1), json!({ "level": null })),
            bare,
        ],
        rules,
    );
    let settings = SarifSettings {
        severity: BTreeMap::from([("GHSA-low".to_owned(), Severity::Low)]),
        ..SarifSettings::default()
    };
    let fs = tmp.import(&doc, &config(BTreeMap::from([("osv-scanner".to_owned(), settings)]))).unwrap().findings;
    let got: Vec<_> = fs.iter().map(|f| f.severity).collect();
    use Severity::*;
    assert_eq!(got, [High, Low, Medium, High, Low, Medium]);
}

#[test]
fn a_secret_scanners_findings_are_high_whatever_it_says_unless_the_config_names_the_rule() {
    let tmp = Tmp::new(&[]);
    // gitleaks writes neither a level nor a security-severity.
    let mut bare = result("github-pat", "a.ts", 1);
    bare.as_object_mut().unwrap().remove("level");
    let results = vec![
        bare,
        with(result("generic-api-key", "a.ts", 2), json!({ "level": "note" })),
        with(result("scored", "a.ts", 3), json!({ "properties": { "security-severity": "2.0" } })),
        result("example-key", "a.ts", 4),
    ];
    let severities = |driver: &str, config: &Config| -> Vec<Severity> {
        let doc = log(driver, results.clone(), json!([]));
        tmp.import(&doc, config).unwrap().findings.iter().map(|f| f.severity).collect()
    };
    use Severity::*;
    let none = config(BTreeMap::new());
    assert_eq!(severities("gitleaks", &none), [High, High, High, High]);
    // The nearest tool that is no secret scanner: SARIF's default, its level, its score.
    assert_eq!(severities("semgrep", &none), [Medium, Low, Low, Medium]);
    let lowered =
        SarifSettings { severity: BTreeMap::from([("example-key".to_owned(), Low)]), ..SarifSettings::default() };
    let named = config(BTreeMap::from([("gitleaks".to_owned(), lowered)]));
    assert_eq!(severities("gitleaks", &named), [High, High, High, Low]);
}

/// gitleaks' fingerprints, as it writes them reading files (`commit` empty)
/// or history.
fn gitleaks_at(line: u32, commit: &str, author: &str) -> Value {
    let fps = json!({ "commitSha": commit, "email": "", "author": author, "date": "", "commitMessage": "" });
    with(result("github-pat", "a.js", line), json!({ "partialFingerprints": fps }))
}

#[test]
fn a_secret_scanners_empty_fingerprints_leave_the_key_to_a_hash_of_the_line() {
    let keys = |text: &str, lines: &[u32]| -> Vec<String> {
        let tmp = Tmp::new(&[("a.js", text)]);
        let results = lines.iter().map(|l| gitleaks_at(*l, "", "")).collect();
        tmp.findings(&log("gitleaks", results, json!([]))).into_iter().map(|f| f.key).collect()
    };
    let was = keys("const a = 'one';\nconst b = 'two';\n", &[1, 2]);
    assert_ne!(was[0], was[1], "two secrets of one rule in one file");
    assert!(was.iter().all(|k| k.len() == 17 && k.starts_with('#')), "never the line itself: {was:?}");
    let replaced = keys("const a = 'one';\nconst b = 'three';\n", &[1, 2]);
    assert_eq!(replaced[0], was[0]);
    assert_ne!(replaced[1], was[1], "another secret in its place is new");
    let moved = keys("\n\nconst b = 'two';\nconst a = 'one';\n", &[4, 3]);
    assert_eq!(moved, was, "a secret whose line only moved is not");
    // The nearest tool that is no secret scanner keeps the line, as before.
    let tmp = Tmp::new(&[("a.js", "const a = 'one';\n")]);
    let plain = tmp.findings(&log("semgrep", vec![gitleaks_at(1, "", "")], json!([])));
    assert_eq!(plain[0].key, "const a = 'one';");
}

#[test]
fn a_secret_found_in_history_is_keyed_by_its_commit_not_its_author() {
    let tmp = Tmp::new(&[]);
    let doc = log("gitleaks", vec![gitleaks_at(1, "c0ffee", "ana"), gitleaks_at(9, "decade", "ana")], json!([]));
    let keys: Vec<String> = tmp.findings(&doc).into_iter().map(|f| f.key).collect();
    assert_eq!(keys, ["c0ffee", "decade"]);
    let other = tmp.findings(&log("semgrep", vec![gitleaks_at(1, "c0ffee", "ana")], json!([])));
    assert_eq!(other[0].key, "ana", "another tool: its first fingerprint by name");
}

#[test]
fn a_level_outside_sarifs_enumeration_is_an_error() {
    let tmp = Tmp::new(&[]);
    // From a secret scanner too: its findings are high whatever it wrote (#195),
    // but a log that is not SARIF is not read as if it were.
    for driver in ["t", "gitleaks"] {
        let doc = log(driver, vec![with(result("r", "x", 1), json!({ "level": "fatal" }))], json!([]));
        let Err(Error::Sarif(m)) = tmp.import(&doc, &config(BTreeMap::new())) else { panic!("{driver}: an error") };
        assert!(m.contains("in.sarif") && m.contains("fatal"), "{driver}: {m}");
    }
    // The nearest log that is one: a level SARIF has, which a secret scanner's finding is still high over.
    let doc = log("gitleaks", vec![with(result("r", "x", 1), json!({ "level": "none" }))], json!([]));
    let read = tmp.import(&doc, &config(BTreeMap::new())).unwrap().findings;
    assert_eq!(read.iter().map(|f| f.severity).collect::<Vec<_>>(), [Severity::High]);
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
    let Err(Error::Sarif(m)) = import_sarif(&tmp.0, std::slice::from_ref(&bad), &config(BTreeMap::new())) else {
        panic!("an error")
    };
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
    let rules =
        json!([{ "id": "home.ci.work.rules.semgrep.tidemark.ssrf", "properties": { "security-severity": "8.1" } }]);
    let fs = tmp.findings(&log(
        "Semgrep OSS",
        vec![result("home.ci.work.rules.semgrep.tidemark.ssrf", "a", 1), result("tmp.x.tidemark.ssrf", "b", 1)],
        rules,
    ));
    assert_eq!(
        fs.iter().map(|f| (f.rule.as_str(), f.severity)).collect::<Vec<_>>(),
        [("tidemark.ssrf", Severity::High), ("tidemark.ssrf", Severity::High)]
    );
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
    assert_eq!(
        got,
        [
            ("TokenPermissionsID", Severity::High, ".github/workflows/ci.yml", 1),
            ("PinnedDependenciesID", Severity::Medium, "(no file)", 0)
        ]
    );
    assert_eq!((fs[1].key.as_str(), fs[1].message.as_str()), ("score is 3\nmore", "score is 3"));
}

#[test]
fn jscpds_clones_are_relative_to_its_srcroot_and_keyed_by_content_hash() {
    let tmp = Tmp::new(&[("src/a.ts", "export function a() {}\n")]);
    let doc = json!({ "version": "2.1.0", "runs": [{ "tool": { "driver": { "name": "jscpd" } },
        "originalUriBaseIds": { "%SRCROOT%": { "uri": format!("file://{}/", tmp.uri_path()) } },
        "results": [{ "ruleId": "jscpd/duplicate-code", "message": { "text": "dup" }, "partialFingerprints": { "jscpdCloneHash/v1": "9f2c" },
            "locations": [{ "physicalLocation": { "artifactLocation": { "uri": "src/a.ts", "uriBaseId": "%SRCROOT%" }, "region": { "startLine": 4 } } }] }] }] });
    let f = &tmp.findings(&doc)[0];
    assert_eq!(
        (f.rule.as_str(), f.file.as_str(), f.line, f.key.as_str()),
        ("jscpd/duplicate-code", "src/a.ts", 4, "9f2c")
    );
}

#[test]
fn paths_are_decoded_and_made_relative_to_the_root() {
    let tmp = Tmp::new(&[]);
    let (root, uri_root) = (tmp.0.display().to_string(), tmp.uri_path());
    let file = |uri: &str| tmp.findings(&log("t", vec![result("r", uri, 1)], json!([])))[0].file.clone();
    assert_eq!(file("src/a%20b.ts"), "src/a b.ts");
    assert_eq!(file("./src/../src/c.ts"), "src/c.ts");
    assert_eq!(file(&format!("file://{uri_root}/src/d.ts")), "src/d.ts");
    assert_eq!(file(&format!("file://localhost{uri_root}/e%C3%A9.ts")), "eé.ts");
    assert_eq!(file(&format!("{root}/f.ts")), "f.ts");
    assert_eq!(file("../outside.ts"), "../outside.ts");
    let mut undefined_base = result("r", "g.ts", 1);
    undefined_base["locations"][0]["physicalLocation"]["artifactLocation"]["uriBaseId"] = json!("%SRCROOT%");
    assert_eq!(
        tmp.findings(&log("t", vec![undefined_base], json!([])))[0].file,
        "g.ts",
        "an undefined base is the root"
    );
    for bad in ["a%zz.ts", "a%c3.ts", "file://elsewhere/x.ts"] {
        assert!(
            tmp.import(&log("t", vec![result("r", bad, 1)], json!([])), &config(BTreeMap::new())).is_err(),
            "{bad}"
        );
    }
}

#[test]
fn a_key_is_never_read_from_outside_the_root() {
    assert_eq!(
        Tmp::new(&[]).findings(&log("t", vec![result("r", "../../../../../../etc/hosts", 1)], json!([])))[0].key,
        "r here"
    );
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
fn a_drivers_exclude_drops_its_findings_and_not_another_drivers() {
    let tmp = Tmp::new(&[]);
    let settings = SarifSettings { exclude: vec!["vendor/**".to_owned()], ..SarifSettings::default() };
    let cfg = config(BTreeMap::from([("osv-scanner".to_owned(), settings)]));
    let doc = log(
        "osv-scanner",
        vec![result("A", "package-lock.json", 1), result("B", "vendor/x/package-lock.json", 1)],
        json!([]),
    );
    assert_eq!(tmp.import(&doc, &cfg).unwrap().findings.iter().map(|f| f.rule.as_str()).collect::<Vec<_>>(), ["A"]);
    let other = log("trivy", vec![result("B", "vendor/x/package-lock.json", 1)], json!([]));
    let imported = tmp.import(&other, &cfg).unwrap();
    assert_eq!((imported.findings.len(), imported.drivers.len()), (1, 1));
}

/// #155: an API contract linter's results (shaped as Spectral writes them:
/// no fingerprints, a YAML file and line) ratchet like any tool's — the key
/// is the flagged line's text, so the finding survives the contract growing
/// above it.
#[test]
fn a_contract_linters_findings_keep_their_key_when_the_contract_moves() {
    let contract = "openapi: 3.1.0\npaths:\n  /users:\n    get:\n      responses: {}\n";
    let tmp = Tmp::new(&[("api/openapi.yaml", contract)]);
    let doc = log("spectral", vec![result("operation-description", "api/openapi.yaml", 4)], json!([]));
    let before = tmp.findings(&doc);
    std::fs::write(tmp.0.join("api/openapi.yaml"), format!("# grown\ninfo: {{}}\n{contract}")).unwrap();
    let doc = log("spectral", vec![result("operation-description", "api/openapi.yaml", 6)], json!([]));
    let after = tmp.findings(&doc);
    assert_eq!((before.len(), after.len()), (1, 1));
    assert_eq!(before[0].check, "sarif:spectral");
    assert_eq!(before[0].baseline_key(), after[0].baseline_key(), "the line moved; the key did not");
    // The nearest miss: a different flagged line is a different finding.
    let doc = log("spectral", vec![result("operation-description", "api/openapi.yaml", 7)], json!([]));
    assert_ne!(tmp.findings(&doc)[0].baseline_key(), before[0].baseline_key());
}

/// #37: a workflow linter's results, shaped as zizmor 1.33 and actionlint's
/// SARIF template write them — no fingerprints, a rule id with the tool's
/// prefix (zizmor) or a `%SRCROOT%` base (actionlint) — keep their key when
/// the workflow grows a job above the flagged step.
#[test]
fn a_workflow_linters_findings_keep_their_key_when_the_workflow_grows() {
    let workflow =
        "on: push\njobs:\n  test:\n    runs-on: ubuntu-24.04\n    steps:\n      - uses: actions/checkout@v5\n";
    let grown = format!("{workflow}  lint:\n    runs-on: ubuntu-24.04\n    steps:\n      - run: npm run lint\n");
    let grown =
        grown.replacen("jobs:\n", "jobs:\n  first:\n    runs-on: ubuntu-24.04\n    steps:\n      - run: true\n", 1);
    let tmp = Tmp::new(&[(".github/workflows/ci.yml", workflow)]);
    let zizmor = |line: u32| {
        let r = with(
            result("zizmor/unpinned-uses", ".github/workflows/ci.yml", line),
            json!({ "level": "error", "kind": "fail",
                "properties": { "zizmor/confidence": "High", "zizmor/severity": "High" } }),
        );
        log("zizmor", vec![r], json!([{ "id": "zizmor/unpinned-uses", "name": "unpinned-uses" }]))
    };
    let actionlint = |line: u32| {
        let mut r = result("action", ".github/workflows/ci.yml", line);
        r["locations"][0]["physicalLocation"]["artifactLocation"]["uriBaseId"] = json!("%SRCROOT%");
        log("GitHub Actions lint", vec![r], json!([{ "id": "action", "defaultConfiguration": { "level": "error" } }]))
    };
    let before = [tmp.findings(&zizmor(6)), tmp.findings(&actionlint(6))].concat();
    std::fs::write(tmp.0.join(".github/workflows/ci.yml"), &grown).unwrap();
    let after = [tmp.findings(&zizmor(10)), tmp.findings(&actionlint(10))].concat();
    let checks: Vec<_> = before.iter().map(|f| (f.check.as_str(), f.rule.as_str(), f.key.as_str())).collect();
    assert_eq!(
        checks,
        [
            ("sarif:zizmor", "zizmor/unpinned-uses", "- uses: actions/checkout@v5"),
            ("sarif:github-actions-lint", "action", "- uses: actions/checkout@v5")
        ]
    );
    assert_eq!(before[0].severity, Severity::High);
    let keys = |fs: &[Finding]| fs.iter().map(Finding::baseline_key).collect::<Vec<_>>();
    assert_eq!(keys(&before), keys(&after), "the step moved; the keys did not");
    // The nearest miss: another step flagged is another finding.
    assert_ne!(tmp.findings(&zizmor(14))[0].baseline_key(), before[0].baseline_key());
}

#[test]
fn the_action_registry_steps_sarif_ratchets_by_ecosystem_and_name() {
    // What src/registries writes (test/registries.test.mjs asserts it is this file).
    let doc: Value =
        serde_json::from_str(include_str!("../../../../test/fixtures/registries/findings.sarif.json")).unwrap();
    let tmp = Tmp::new(&[("web/package.json", "{}")]);
    let got: Vec<(String, String, Severity, u32, String)> = tmp
        .findings(&doc)
        .into_iter()
        .map(|f| (f.check, f.rule, f.severity, f.line, format!("{}|{}", f.file, f.key)))
        .collect();
    let row = |rule: &str, severity, key: &str| {
        ("sarif:tidemark-registries".to_owned(), rule.to_owned(), severity, 0, format!("web/package.json|{key}"))
    };
    assert_eq!(
        got,
        [
            row("missing", Severity::High, "npm:tidemark-no-such-pkg-zz9"),
            row("young", Severity::Medium, "npm:left-pad")
        ]
    );
}
