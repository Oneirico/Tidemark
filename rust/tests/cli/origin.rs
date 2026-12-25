//! What the JSON report says of where it came from (#194), and what it says
//! of an imported tool (#195): the facts a program reading it depends on.
use serde_json::{Value, json};

use super::{Repo, clean};

fn report(r: &Repo, more: &[&str]) -> (String, Value) {
    let mut args = vec!["report", "--format", "json"];
    args.extend(more);
    let (code, out, err) = r.run(&args);
    assert_eq!(code, 0, "{out}{err}");
    let v = serde_json::from_str(&out).unwrap();
    (out, v)
}

#[test]
fn the_json_names_its_format_version_and_commit_and_is_the_same_bytes_in_another_checkout() {
    let a = clean("origin-a");
    a.write("src/bad.js", "export function bad( {\n  return 1;\n");
    let head = a.init_git();
    let b = Repo::new("origin-b");
    b.git(&["clone", "-q", a.dir.to_str().unwrap(), "."]);
    let (first, v) = report(&a, &[]);
    assert_eq!(v["format"], "tidemark/report@1");
    assert_eq!(v["tidemark"], env!("CARGO_PKG_VERSION"));
    assert_eq!(v["commit"], head.as_str());
    assert_eq!(v["root"], ".");
    assert_eq!(v["totals"]["new"], 1, "a report with a finding in it");
    assert_eq!(first, report(&b, &[]).0, "one commit, two folders");
    assert_eq!(first, report(&a, &[]).0, "and twice in one");
    assert!(!first.contains(a.dir.to_str().unwrap()), "no path of this machine");
}

#[test]
fn the_root_is_its_path_in_the_repository_and_outside_one_there_is_no_commit() {
    let r = clean("origin-inside");
    r.init_git();
    let (code, out, err) = r.exec(&["report", "--format", "json", "--root", "src"], "", &[]);
    assert_eq!(code, 0, "{out}{err}");
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["root"], "src");
    assert!(v["commit"].is_string());

    let plain = clean("origin-outside");
    let (out, v) = report(&plain, &[]);
    assert_eq!(v["root"], ".");
    assert!(v.get("commit").is_none(), "{out}");
    let unborn = clean("origin-unborn");
    unborn.git(&["init", "-q", "-b", "main"]);
    assert!(report(&unborn, &[]).1.get("commit").is_none(), "no commit yet");
}

fn sarif(driver: &str, results: Value) -> String {
    json!({ "version": "2.1.0", "runs": [{ "tool": { "driver": { "name": driver } }, "results": results }] })
        .to_string()
}

#[test]
fn an_imported_tool_with_no_results_is_a_check_with_zero_counts_and_one_not_imported_is_absent() {
    let r = clean("origin-ran");
    r.write("trivy.sarif", &sarif("Trivy", json!([])));
    let (_, v) = report(&r, &["--import", "trivy.sarif"]);
    assert_eq!(v["checks"]["sarif:trivy"], json!({ "high": 0, "medium": 0, "low": 0, "new": 0 }), "ran, and clean");
    let (_, v) = report(&r, &[]);
    assert!(v["checks"].get("sarif:trivy").is_none(), "not run");
}

#[test]
fn a_secret_with_no_severity_counts_as_high() {
    let r = clean("origin-secret");
    r.write("src/k.js", "export const k = 'not-a-real-key';\n");
    let leak = json!([{ "ruleId": "generic-api-key", "message": { "text": "a key" },
        "locations": [{ "physicalLocation": { "artifactLocation": { "uri": "src/k.js" }, "region": { "startLine": 1 } } }] }]);
    r.write("gitleaks.sarif", &sarif("gitleaks", leak));
    let (_, v) = report(&r, &["--import", "gitleaks.sarif"]);
    assert_eq!(v["checks"]["sarif:gitleaks"], json!({ "high": 1, "medium": 0, "low": 0, "new": 1 }));
}
