//! The binary end to end, on throwaway repositories. A syntax error in a `.js`
//! file is the simplest finding to plant: the `parse` check reports it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

struct Repo {
    dir: PathBuf,
}

impl Repo {
    fn new(name: &str) -> Repo {
        static N: AtomicU32 = AtomicU32::new(0);
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let unique =
            format!("tidemark-cli-{name}-{}-{nanos}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed));
        let dir = std::env::temp_dir().join(unique);
        std::fs::create_dir_all(&dir).unwrap();
        Repo { dir }
    }

    fn write(&self, rel: &str, body: &str) -> &Repo {
        let path = self.dir.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
        self
    }

    fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.dir.join(rel)).unwrap()
    }

    /// Exit code, stdout, stderr.
    fn run(&self, args: &[&str]) -> (i32, String, String) {
        let out = Command::new(env!("CARGO_BIN_EXE_tidemark"))
            .args(args)
            .arg("--root")
            .arg(&self.dir)
            .current_dir(&self.dir)
            .output()
            .unwrap();
        let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
        (out.status.code().unwrap_or(-1), text(&out.stdout), text(&out.stderr))
    }

    fn code(&self, args: &[&str]) -> i32 {
        self.run(args).0
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn clean(name: &str) -> Repo {
    let r = Repo::new(name);
    r.write("src/a.js", "export function a(x) {\n  return x + 1;\n}\n");
    r
}

fn broken(name: &str) -> Repo {
    let r = clean(name);
    r.write("src/bad.js", "export function bad( {\n  return 1;\n");
    r
}

const BASELINE: &str = ".tidemark/baseline.json";

fn assert_path(p: &Path) {
    assert!(p.exists(), "{} was not written", p.display());
}

#[test]
fn a_clean_repository_passes() {
    let r = clean("clean");
    let (code, out, err) = r.run(&["check"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("0 above the mark"), "{out}");
}

#[test]
fn a_new_finding_fails_check_and_report_does_not_fail() {
    let r = broken("new");
    let (code, out, _) = r.run(&["check"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("src/bad.js") && out.contains("FAIL"), "{out}");
    let (code, out, _) = r.run(&["report"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("[new]"), "{out}");
}

#[test]
fn the_baseline_records_the_debt_and_check_then_passes() {
    let r = broken("baseline");
    let (code, out, err) = r.run(&["baseline"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("baseline created with"), "{out}");
    assert_path(&r.dir.join(BASELINE));
    assert_eq!(r.code(&["check"]), 0);
    // New debt on top of the mark fails again.
    r.write("src/worse.js", "const = 1;\n");
    assert_eq!(r.code(&["check"]), 1);
}

#[test]
fn a_misspelt_count_in_the_baseline_is_refused_not_passed() {
    // ADR-0003 §1: `"count"` for `"n"` let the JavaScript pass what it should fail.
    let r = broken("count");
    assert_eq!(r.code(&["baseline"]), 0);
    let text = r.read(BASELINE);
    assert!(text.contains("\"n\""), "{text}");
    r.write(BASELINE, &text.replace("\"n\"", "\"count\""));
    r.write("src/worse.js", "const = 1;\n");
    let (code, out, err) = r.run(&["check"]);
    assert_eq!(code, 2, "{out}{err}");
    assert!(err.contains("baseline"), "{err}");
}

#[test]
fn a_null_floor_is_refused_not_passed() {
    // ADR-0003 §1: `3 >= null` is true, so a null floor passed any count.
    let r = clean("null-floor");
    r.write(
        BASELINE,
        "{\n  \"version\": 2,\n  \"entries\": {},\n  \"floors\": {\n    \"parse|src/a.js|tests\": null\n  }\n}\n",
    );
    let (code, out, err) = r.run(&["check"]);
    assert_eq!(code, 2, "{out}{err}");
}

#[test]
fn a_version_1_baseline_is_refused() {
    let r = clean("v1");
    r.write(BASELINE, "{\n  \"version\": 1,\n  \"entries\": {}\n}\n");
    assert_eq!(r.code(&["check"]), 2);
}

#[test]
fn an_unknown_config_key_is_refused() {
    let r = clean("config");
    r.write(".tidemark/config.json", "{\n  \"chekcs\": {}\n}\n");
    let (code, _, err) = r.run(&["check"]);
    assert_eq!(code, 2);
    assert!(err.contains("chekcs"), "{err}");
}

#[test]
fn reports_as_json_and_sarif_to_a_file() {
    let r = broken("formats");
    assert_eq!(r.code(&["report", "--format", "json", "--output", "out.json"]), 0);
    let v: serde_json::Value = serde_json::from_str(&r.read("out.json")).unwrap();
    assert_eq!(v["tool"], "tidemark");
    assert_eq!(v["totals"]["new"], 1);
    assert_eq!(v["findings"][0]["check"], "parse");
    let (code, out, _) = r.run(&["check", "--format", "sarif"]);
    assert_eq!(code, 1);
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["runs"][0]["results"][0]["baselineState"], "new");
}

#[test]
fn init_writes_a_config_and_baseline_and_will_not_overwrite() {
    let r = broken("init");
    let (code, out, err) = r.run(&["init", "--own-domain", "example.org"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(r.read(".tidemark/config.json").contains("example.org"));
    assert_eq!(r.code(&["check"]), 0);
    assert_eq!(r.code(&["init"]), 2);
    assert_eq!(r.code(&["init", "--force"]), 0);
}

#[test]
fn only_runs_the_checks_named() {
    let r = broken("only");
    let (code, out, _) = r.run(&["check", "--only", "nothing"]);
    assert_eq!(code, 0, "{out}");
}

// These need no engine: the shell answers them itself.

#[test]
fn usage_errors_exit_2() {
    let r = Repo::new("usage");
    for args in [&["lint"][..], &["--fast"], &["--format", "xml"], &["check", "--only"]] {
        let (code, _, err) = r.run(args);
        assert_eq!(code, 2, "{args:?}");
        assert!(err.starts_with("tidemark: "), "{err}");
    }
}

#[test]
fn what_is_not_rebuilt_yet_is_refused() {
    let r = Repo::new("not-yet");
    let (code, _, err) = r.run(&["sweep"]);
    assert_eq!(code, 2);
    assert!(err.contains("ADR-0003 §2.3"), "{err}");
    for args in [&["mutate"][..], &["hook", "edit"], &["check", "--base", "main"], &["check", "--changed"]] {
        let (code, _, err) = r.run(args);
        assert_eq!(code, 2, "{args:?}");
        assert!(err.contains("not rebuilt yet (#61)"), "{err}");
    }
}

#[test]
fn help_checks_and_version_answer() {
    let r = Repo::new("simple");
    let (code, out, _) = r.run(&["help"]);
    assert_eq!(code, 0);
    assert!(out.contains("tidemark <command>"));
    let (code, out, _) = r.run(&["checks"]);
    assert_eq!(code, 0);
    assert!(out.contains("parse"));
    let (code, out, _) = r.run(&["--version"]);
    assert_eq!((code, out.trim()), (0, env!("CARGO_PKG_VERSION")));
}

#[test]
fn an_engine_error_exits_2_never_0() {
    // With the engine stubbed this is its error; with it built, a broken config.
    let r = clean("engine-error");
    r.write(".tidemark/config.json", "{ not json");
    let (code, _, err) = r.run(&["check"]);
    assert_eq!(code, 2);
    assert!(err.starts_with("tidemark: "), "{err}");
}

#[test]
fn the_committed_schema_is_what_tidemark_schema_prints() {
    let r = Repo::new("schema");
    let (code, printed, _) = r.run(&["schema"]);
    assert_eq!(code, 0);
    let committed = Path::new(env!("CARGO_MANIFEST_DIR")).join("../schema/config.schema.json");
    let committed = std::fs::read_to_string(committed).unwrap();
    assert!(
        printed == committed,
        "schema/config.schema.json is stale — run `cargo run --manifest-path rust/Cargo.toml -q -- schema > schema/config.schema.json`"
    );
    let schema: serde_json::Value = serde_json::from_str(&printed).unwrap();
    assert_eq!(schema["properties"]["checks"]["properties"]["size"]["anyOf"][0]["const"], false);
}
