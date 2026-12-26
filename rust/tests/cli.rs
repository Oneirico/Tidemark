//! The binary end to end, on throwaway repositories. A syntax error in a `.js`
//! file is the simplest finding to plant: the `parse` check reports it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

#[path = "cli/help.rs"]
mod help;
#[path = "cli/origin.rs"]
mod origin;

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
        let mut all: Vec<&str> = args.to_vec();
        let root = self.dir.to_str().unwrap();
        all.extend(["--root", root]);
        self.exec(&all, "", &[])
    }

    /// The binary as a hook runs it: no `--root`, stdin and the environment given.
    fn exec(&self, args: &[&str], input: &str, env: &[(&str, &str)]) -> (i32, String, String) {
        use std::io::Write;
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_tidemark"));
        cmd.args(args).current_dir(&self.dir).envs(GIT_ENV.iter().copied()).env_remove("TIDEMARK_BASE");
        cmd.env_remove("CLAUDE_PROJECT_DIR").envs(env.iter().copied());
        cmd.stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped());
        let mut child = cmd.stderr(std::process::Stdio::piped()).spawn().unwrap();
        child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
        let out = child.wait_with_output().unwrap();
        let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
        (out.status.code().unwrap_or(-1), text(&out.stdout), text(&out.stderr))
    }

    /// git in the repository, as a person would run it; its trimmed stdout.
    fn git(&self, args: &[&str]) -> String {
        let out = Command::new("git").args(args).current_dir(&self.dir).envs(GIT_ENV.iter().copied()).output().unwrap();
        assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    }

    /// `git init`, then a first commit of what is there.
    fn init_git(&self) -> String {
        self.git(&["init", "-q", "-b", "main"]);
        self.commit(&[])
    }

    fn commit(&self, files: &[(&str, &str)]) -> String {
        for (rel, body) in files {
            self.write(rel, body);
        }
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "--allow-empty", "-m", "c"]);
        self.git(&["rev-parse", "HEAD"])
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

/// Neither the person's git config nor the system's reaches a test.
const GIT_ENV: &[(&str, &str)] = &[
    ("GIT_AUTHOR_NAME", "t"),
    ("GIT_AUTHOR_EMAIL", "t@example.test"),
    ("GIT_COMMITTER_NAME", "t"),
    ("GIT_COMMITTER_EMAIL", "t@example.test"),
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_CONFIG_NOSYSTEM", "1"),
];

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

/// A committed repository with a file over `size`'s limit, `size` set by
/// `mode`: HEAD's commit time is the "today" an end date is weighed against.
fn report_only(name: &str, mode: &str) -> Repo {
    let r = Repo::new(name);
    let config = format!("{{ \"checks\": {{ \"size\": {{ \"maxFileLines\": 5{mode} }} }} }}\n");
    r.write(".tidemark/config.json", &config).write("src/long.js", &lines(8, "a"));
    r.init_git();
    r
}

#[test]
fn a_report_only_check_shows_its_findings_and_never_fails_check() {
    let r = report_only("report-only", ", \"mode\": \"report-only\", \"until\": \"2999-12-31\"");
    let (code, out, err) = r.run(&["check"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("1 check report-only, never failing: size (") && out.contains("until 2999-12-31)"), "{out}");
    let (_, json, _) = r.run(&["report", "--format", "json"]);
    assert!(json.contains("\"advisory\": true") || json.contains("\"advisory\":true"), "{json}");
    // Without an end date, too; and without the mode, the same file fails.
    assert_eq!(report_only("report-only-undated", ", \"mode\": \"report-only\"").code(&["check"]), 0);
    assert_eq!(report_only("report-only-none", "").code(&["check"]), 1);
}

#[test]
fn after_its_end_date_a_report_only_check_enforces_and_says_so() {
    let r = report_only("report-only-ended", ", \"mode\": \"report-only\", \"until\": \"2020-01-01\"");
    let (code, out, _) = r.run(&["check"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("report-only ended, enforcing: size (until 2020-01-01)") && out.contains("FAIL"), "{out}");
    let bad = report_only("report-only-bad", ", \"mode\": \"report-only\", \"until\": \"2027-02-30\"");
    let (code, _, err) = bad.run(&["check"]);
    assert_eq!(code, 2);
    assert!(err.contains("checks.size.until: must be a date"), "{err}");
}

#[test]
fn a_check_that_reports_only_by_design_is_unaffected_by_the_mode_and_its_ceiling_still_applies() {
    let repo = |name: &str, settings: &str| {
        let r = Repo::new(name);
        r.write(".tidemark/config.json", &format!("{{ \"checks\": {{ \"literals\": {{ {settings} }} }} }}\n"));
        for (i, rel) in ["a.py", "b.py", "c.py"].iter().enumerate() {
            r.write(rel, &format!("def f{i}(t):\n    if not t:\n        raise Refused('tenant is required here')\n"));
        }
        r.init_git();
        r
    };
    let ended = "\"mode\": \"report-only\", \"until\": \"2020-01-01\"";
    // An ended mode does not make advisory findings gate...
    assert_eq!(repo("literals-ended", ended).code(&["check"]), 0);
    // ...the ceiling does, as without the mode, and the mode while it lasts holds it.
    assert_eq!(repo("literals-ceiling", &format!("{ended}, \"ceiling\": 2")).code(&["check"]), 1);
    assert_eq!(repo("literals-no-mode", "\"ceiling\": 2").code(&["check"]), 1);
    let lasting = "\"mode\": \"report-only\", \"until\": \"2999-12-31\", \"ceiling\": 2";
    assert_eq!(repo("literals-lasting", lasting).code(&["check"]), 0);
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

/// An adopter reads these lines outside Tidemark's repository (#29): counts
/// read as English, and the next step is a link, not a path of ours.
#[test]
fn init_and_check_speak_of_one_finding_and_link_the_guide_at_their_tag() {
    let r = broken("words");
    let (_, out, _) = r.run(&["init"]);
    assert!(out.contains("(2 files read)"), "{out}");
    assert!(out.contains(" parse            1 finding recorded\n"), "{out}");
    assert!(out.contains(" env              0 findings recorded\n"), "{out}");
    let tag = format!(
        "https://github.com/Oneirico/tidemark/blob/v{}/docs/adopting.md#4-gate-in-ci",
        env!("CARGO_PKG_VERSION")
    );
    assert!(out.contains(&tag), "{out}");
    assert!(!out.contains("(docs/adopting.md)"), "{out}");
    r.write(".tidemark/baseline.json", "{\"version\": 2, \"entries\": {}}\n");
    let (code, out, _) = r.run(&["check"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("tidemark: 2 files, checks:"), "{out}");
    assert!(out.contains("  1 finding (high 0, medium 1"), "{out}");
    assert!(out.contains("FAIL: 1 new finding. Fix each"), "{out}");
    assert!(!out.contains("(s)"), "{out}");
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
fn sweep_is_not_the_binarys_and_says_where_it_is() {
    let r = Repo::new("not-yet");
    let (code, _, err) = r.run(&["sweep"]);
    assert_eq!(code, 2);
    assert!(err.contains("ADR-0003 §2.3"), "{err}");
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
fn coverage_a_missing_layer_file_exits_2_and_a_present_one_gates_and_reports_shares() {
    let r = clean("coverage");
    r.write(".tidemark/config.json", r#"{"coverage": {"layers": {"unit": {"lcov": "lcov.info"}}}}"#);
    r.write("src/a.js", "export function a() {\n  return 1;\n}\n");
    let (code, _, err) = r.run(&["check", "--coverage"]);
    assert_eq!(code, 2);
    assert!(err.starts_with("tidemark: coverage.layers.unit: lcov.info: "), "{err}");
    r.write("lcov.info", "SF:src/a.js\nDA:2,0\nend_of_record\n");
    let (code, out, _) = r.run(&["check", "--coverage", "--format", "json"]);
    assert_eq!(code, 1, "{out}");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["findings"][0]["rule"], "uncovered");
    assert_eq!(v["coverage"]["modules"]["src"]["uncovered"].as_f64(), Some(1.0));
    // The nearest pass: the same run without the flag reads no LCOV.
    let (code, out, _) = r.run(&["check", "--format", "json"]);
    assert!(code == 0 && !out.contains("\"coverage\""), "{out}");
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
        "schema/config.schema.json is stale — run `(cd rust && cargo run -q -- schema) > schema/config.schema.json`"
    );
    let schema: serde_json::Value = serde_json::from_str(&printed).unwrap();
    assert_eq!(schema["properties"]["checks"]["properties"]["size"]["anyOf"][0]["const"], false);
}

#[test]
fn the_language_table_in_the_docs_is_what_tidemark_languages_prints() {
    let r = Repo::new("languages");
    let (code, printed, _) = r.run(&["languages"]);
    assert_eq!(code, 0);
    let doc = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/checks.md");
    let doc = std::fs::read_to_string(doc).unwrap();
    let (_, rest) = doc.split_once("<!-- tidemark languages: start -->\n").unwrap();
    let (committed, _) = rest.split_once("<!-- tidemark languages: end -->").unwrap();
    assert!(printed == committed, "docs/checks.md's table of languages is stale — run `npm run docs:languages`");
    assert!(printed.contains("| `test-mocks` |") && printed.contains("**no**"), "{printed}");
}

#[test]
fn the_report_names_once_the_languages_a_check_skipped_and_the_gate_does_not() {
    let r = Repo::new("unread");
    r.write("src/a.test.js", "test('a', () => { expect(1).toBe(1); });\n");
    // JavaScript's pack has what test-mocks needs: nothing is skipped.
    let (code, out, _) = r.run(&["report", "--only", "test-mocks"]);
    assert!(code == 0 && !out.contains("not read"), "{out}");
    r.write("test/runtests.jl", "using Test\n@test 1 == 1\n");
    let (code, out, _) = r.run(&["report", "--only", "test-mocks"]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(out.matches("not read").count(), 1, "{out}");
    assert!(out.contains("  test-mocks: julia\n"), "{out}");
    let (_, out, _) = r.run(&["check", "--only", "test-mocks"]);
    assert!(!out.contains("not read"), "{out}");
}

// --base, --changed and hotspots (#51–#53), over throwaway git repositories.

const SIZE: &str = "{ \"checks\": { \"size\": { \"maxFileLines\": 5, \"maxFunctionLines\": 4 } } }\n";

fn lines(n: usize, name: &str) -> String {
    (0..n).map(|i| format!("export const {name}{i} = {i};\n")).collect()
}

const LONG: &str = "export function grow(a) {\n  a++;\n  a++;\n  a++;\n  a++;\n  a++;\n  a++;\n  return a;\n}\n";

fn git_repo(name: &str, files: &[(&str, &str)]) -> (Repo, String) {
    let r = Repo::new(name);
    r.write(".tidemark/config.json", SIZE);
    for (rel, body) in files {
        r.write(rel, body);
    }
    let start = r.init_git();
    (r, start)
}

#[test]
fn base_a_file_that_grew_across_two_stories_fails_against_the_start_though_the_baseline_took_it() {
    let (r, start) = git_repo("base-grew", &[("src/a.ts", &lines(4, "x"))]);
    r.commit(&[("src/a.ts", &lines(5, "x"))]);
    r.commit(&[("src/a.ts", &lines(7, "x"))]);
    assert_eq!(r.code(&["baseline", "--accept-new"]), 0);
    r.commit(&[]);
    assert_eq!(r.code(&["check"]), 0, "the committed baseline holds the grown file");
    let (code, out, err) = r.run(&["check", "--base", &start]);
    assert_eq!(code, 1, "{out}{err}");
    assert!(out.contains("src/a.ts:1  7 code lines"), "{out}");
    assert!(out.contains(&format!("judged against the mark at {} ({start})", &start[..10])), "{out}");
    let (_, json, _) = r.run(&["check", "--base", &start, "--format", "json"]);
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(v["mark"], serde_json::json!({ "kind": "commit", "commit": start, "ref": start }));
    let (_, json, _) = r.run(&["report", "--format", "json"]);
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(v["mark"], serde_json::json!({ "kind": "baseline", "path": ".tidemark/baseline.json" }));
    assert!(v.get("hotspots").is_none());
}

#[test]
fn base_debt_already_there_is_not_new_and_a_bad_ref_or_baseline_with_either_flag_exits_2() {
    let (r, start) = git_repo("base-old", &[("src/a.ts", &lines(9, "x"))]);
    r.commit(&[("src/b.ts", &lines(2, "y"))]);
    assert_eq!(r.code(&["check", "--base", &start]), 0);
    assert_eq!(r.code(&["check"]), 1, "without a baseline file, everything is new");
    let (code, _, err) = r.run(&["check", "--base", "no-such-ref"]);
    assert_eq!(code, 2);
    assert!(err.contains("\"no-such-ref\" is not a commit"), "{err}");
    for flag in [&["--base", start.as_str()][..], &["--changed"]] {
        let mut args = vec!["baseline"];
        args.extend(flag);
        let (code, _, err) = r.run(&args);
        assert_eq!(code, 2, "{args:?}");
        assert!(err.contains("baseline takes neither --base, --changed nor --since"), "{err}");
    }
    assert!(!r.dir.join(BASELINE).exists());
}

fn listing(dir: &Path, out: &mut Vec<String>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    entries.sort();
    for p in entries {
        let meta = std::fs::symlink_metadata(&p).unwrap();
        out.push(format!("{}:{}:{:?}", p.display(), meta.len(), meta.modified().unwrap()));
        if meta.is_dir() {
            listing(&p, out);
        }
    }
}

#[test]
fn base_reads_the_old_tree_without_touching_the_checkout_or_git() {
    let (r, start) = git_repo("base-untouched", &[("src/a.ts", &lines(3, "x"))]);
    r.commit(&[("src/a.ts", &lines(4, "x"))]);
    r.write("src/wip.ts", &lines(2, "w"));
    let status = r.git(&["status", "--porcelain"]);
    let mut before = Vec::new();
    listing(&r.dir, &mut before);
    let (code, out, err) = r.run(&["report", "--base", &start, "--changed"]);
    assert_eq!(code, 0, "{out}{err}");
    let mut after = Vec::new();
    listing(&r.dir, &mut after);
    assert_eq!(after, before);
    assert_eq!(r.git(&["status", "--porcelain"]), status);
}

#[test]
fn changed_names_new_debt_in_the_touched_files_only_and_untracked_files_count() {
    let (r, _) = git_repo("changed", &[("src/old.ts", &lines(9, "o"))]);
    assert_eq!(r.code(&["baseline"]), 0);
    r.commit(&[]);
    r.write("src/new.ts", LONG);
    let (code, out, _) = r.run(&["check", "--changed"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.starts_with("tidemark: 2 to fix in 1 changed file, against the baseline:\n"), "{out}");
    assert!(out.contains("\n  src/new.ts:1  grow() is 9 code lines (limit 4)  [size/function]\n"), "{out}");
    assert!(!out.contains("old.ts"), "{out}");
    r.write("src/new.ts", "export const grow = (a) => a + 6;\n");
    let (code, out, _) = r.run(&["check", "--changed"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.starts_with("tidemark: clean — 1 changed file, against the baseline; "), "{out}");
    assert!(out.contains("cycles") && out.ends_with(" run in the full check\n"), "{out}");
}

#[test]
fn an_edited_stylesheet_is_judged_with_changed_and_against_a_base() {
    let (r, start) = git_repo("sheet", &[("src/a.css", "a { gap: 8px }\n")]);
    r.write("src/a.css", "a { gap: 8px; top: 9px }\n");
    let (code, out, _) = r.run(&["check", "--changed"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains(" to fix in 1 changed file, against the baseline:\n") && out.contains("src/a.css:1"), "{out}");
    assert_eq!(r.code(&["check", "--base", &start]), 1);
    // The nearest pass: another value in place of the one that was there.
    r.write("src/a.css", "a { gap: 10px }\n");
    assert_eq!(r.code(&["check", "--base", &start]), 0);
}

#[test]
fn changed_an_edit_that_grows_an_over_file_fails_one_that_does_not_passes() {
    let (r, _) = git_repo("changed-grow", &[("src/old.ts", &lines(9, "o"))]);
    assert_eq!(r.code(&["baseline"]), 0);
    r.commit(&[]);
    r.write("src/old.ts", &lines(9, "p"));
    assert_eq!(r.code(&["check", "--changed"]), 0);
    r.write("src/old.ts", &lines(10, "p"));
    assert_eq!(r.code(&["check", "--changed"]), 1);
}

#[test]
fn a_full_run_skips_what_git_ignores_and_reads_a_tracked_file_under_an_ignored_folder() {
    let r = clean("full-ignored");
    let bad = "export function bad( {\n  return 1;\n";
    r.write("gen/kept.js", bad);
    // Outside git, the walk reads every file, as it always has.
    let (code, out, _) = r.run(&["check"]);
    assert_eq!(code, 1, "{out}");
    r.write(".gitignore", "gen/\nscratch/\n.claude/\n");
    r.git(&["init", "-q", "-b", "main"]);
    r.git(&["add", "-f", "gen/kept.js"]);
    r.commit(&[]);
    r.write("scratch/a.js", bad);
    r.write(".claude/copy/src/bad.js", bad);
    let (_, json, _) = r.run(&["report", "--format", "json"]);
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    let files: Vec<&str> = v["findings"].as_array().unwrap().iter().filter_map(|f| f["file"].as_str()).collect();
    assert_eq!(files, ["gen/kept.js"], "{json}");
    assert_eq!(r.code(&["baseline", "--accept-new"]), 0);
    assert!(!r.read(BASELINE).contains("scratch/"), "the mark holds no ignored file");
    assert_eq!(r.code(&["check"]), 0);
}

/// #215: a new project, where an agent edits before anything is committed.
#[test]
fn changed_before_the_first_commit_judges_every_file_git_would_track() {
    let r = Repo::new("no-commit");
    r.write(".tidemark/config.json", SIZE);
    r.write(".gitignore", "gen/\n");
    r.write("gen/built.ts", &lines(9, "g"));
    r.write("src/short.ts", &lines(2, "s"));
    r.git(&["init", "-q", "-b", "main"]);
    let (code, out, err) = r.run(&["check", "--changed"]);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(out.starts_with("tidemark: clean — 1 changed file, against the baseline"), "{out}");
    assert_eq!(hook(&r, "edit", "{}", &[]).0, 0);
    r.write("src/long.ts", &lines(9, "x"));
    r.git(&["add", "src/long.ts"]); // staged or not, it is new
    let (code, out, _) = r.run(&["check", "--changed"]);
    assert!(code == 1 && out.contains("src/long.ts:1") && !out.contains("gen/"), "{out}");
    let (code, _, told) = hook(&r, "edit", "{}", &[]);
    assert!(code == 2 && told.contains("src/long.ts:1"), "{code} {told}");
    let (_, json, _) = r.run(&["check", "--changed", "--format", "json"]);
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!((&v["changed"]["against"], &v["changed"]["files"]), (&"HEAD".into(), &2.into()));
    // There is no commit to name, so a base is still refused.
    assert_eq!(r.code(&["check", "--base", "HEAD"]), 2);
    assert_eq!(r.code(&["check", "--base", "main", "--changed"]), 2);
}

#[test]
fn changed_outside_a_git_repository_exits_2_with_a_plain_message() {
    let r = clean("no-git");
    let (code, _, err) = r.run(&["check", "--changed"]);
    assert_eq!(code, 2);
    assert!(err.contains("is not inside a git repository"), "{err}");
    assert!(!err.contains("error:"), "{err}");
}

#[test]
fn hotspots_list_the_files_changed_most_since_the_base_with_their_size_findings() {
    let (r, start) = git_repo(
        "hotspots",
        &[("src/hot.ts", &lines(2, "h")), ("src/warm.ts", &lines(1, "w")), ("test/hot.test.ts", "")],
    );
    r.commit(&[("src/hot.ts", &lines(4, "h")), ("src/warm.ts", &lines(2, "w"))]);
    r.commit(&[("src/hot.ts", &lines(6, "h"))]);
    r.commit(&[("src/hot.ts", &lines(8, "h")), ("test/hot.test.ts", "// t\n")]);
    r.commit(&[("README.md", "x\n")]);
    let (_, json, _) = r.run(&["report", "--base", &start, "--format", "json"]);
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    let row = |h: &serde_json::Value| {
        let n = |k: &str| h[k].as_u64().unwrap();
        (h["file"].as_str().unwrap().to_owned(), n("commits"), n("lines"), h["test"].as_bool().unwrap())
    };
    let rows: Vec<(String, u64, u64, bool)> = v["hotspots"].as_array().unwrap().iter().map(row).collect();
    let want = [("src/hot.ts", 3, 8, false), ("src/warm.ts", 1, 2, false), ("test/hot.test.ts", 1, 0, true)];
    assert_eq!(rows, want.map(|(f, c, l, t)| (f.to_owned(), c, l, t)));
    let size = serde_json::json!([{ "check": "size", "rule": "file", "key": "file", "measure": 8, "message": "8 code lines (limit 5)" }]);
    assert_eq!(v["hotspots"][0]["findings"], size);
    let (_, out, _) = r.run(&["report", "--base", &start]);
    assert!(out.contains(&format!("hotspots since {} ({start})", &start[..10])), "{out}");
    assert!(out.contains("    3 commits      8 lines  src/hot.ts  — size/file file 8\n"), "{out}");
    assert_eq!(r.code(&["check", "--base", &start]), 1, "the gate is unchanged");
}

/// A commit dated `time` (seconds since the epoch), author and committer both.
fn commit_at(r: &Repo, time: i64, files: &[(&str, &str)]) {
    for (rel, body) in files {
        r.write(rel, body);
    }
    r.git(&["add", "-A"]);
    let date = format!("@{time} +0000");
    let out = Command::new("git")
        .args(["commit", "-q", "--allow-empty", "-m", "c"])
        .current_dir(&r.dir)
        .envs(GIT_ENV.iter().copied())
        .envs([("GIT_AUTHOR_DATE", date.as_str()), ("GIT_COMMITTER_DATE", date.as_str())])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
}

fn hot_files(r: &Repo, args: &[&str]) -> Vec<(String, u64)> {
    let (code, json, err) = r.run(&[args, &["--format", "json"]].concat());
    assert_eq!(code, 0, "{err}");
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    let row = |h: &serde_json::Value| (h["file"].as_str().unwrap().to_owned(), h["commits"].as_u64().unwrap());
    v["hotspots"].as_array().unwrap().iter().map(row).collect()
}

#[test]
fn since_ranks_hotspots_by_the_commits_inside_the_window_and_one_a_second_outside_is_not() {
    // HEAD on 2025-11-08 at midnight: 30d starts 2025-10-09 at midnight.
    let head = 1_762_560_000;
    let from = head - 30 * 86_400;
    let r = Repo::new("since");
    r.write(".tidemark/config.json", SIZE);
    r.git(&["init", "-q", "-b", "main"]);
    let files = [("src/hot.ts", &lines(1, "h")), ("src/edge.ts", &lines(1, "e")), ("src/old.ts", &lines(1, "o"))];
    commit_at(&r, from - 86_400, &files.map(|(f, b)| (f, b.as_str())));
    let start = r.git(&["rev-parse", "HEAD"]);
    commit_at(&r, from - 1, &[("src/old.ts", &lines(2, "o"))]);
    commit_at(&r, from, &[("src/edge.ts", &lines(2, "e")), ("src/hot.ts", &lines(2, "h"))]);
    commit_at(&r, head, &[("src/hot.ts", &lines(3, "h"))]);
    let want = [("src/hot.ts".to_owned(), 2), ("src/edge.ts".to_owned(), 1)];
    for window in ["30d", "2025-10-09"] {
        assert_eq!(hot_files(&r, &["report", "--since", window]), want, "{window}");
    }
    assert_eq!(hot_files(&r, &["report", "--since", "2025-10-08"]).len(), 3, "a day earlier takes old.ts in");
    // With --base too, the base judges and the window ranks.
    let (_, json, _) = r.run(&["report", "--base", &start, "--since", "30d", "--format", "json"]);
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(v["mark"]["commit"], start.as_str());
    assert_eq!(v["hotspots"].as_array().unwrap().len(), 2, "{json}");
    assert_eq!(v["hotspotsWindow"], serde_json::json!({ "since": "30d", "from": "2025-10-09T00:00:00Z" }));
    let (_, out, _) = r.run(&["report", "--since", "30d"]);
    assert!(out.contains("hotspots in 30d (since 2025-10-09T00:00:00Z) — "), "{out}");
}

#[test]
fn since_is_refused_by_check_and_baseline_and_when_malformed_or_after_head() {
    let (r, _) = git_repo("since-refused", &[("src/a.ts", &lines(1, "a"))]);
    let refused = [
        (&["check", "--since", "30d"][..], "check takes no --since"),
        (&["baseline", "--since", "30d"], "baseline takes neither --base, --changed nor --since"),
        (&["report", "--since", "30"], "\"30\" is none of these"),
        (&["report", "--since", "30x"], "\"30x\" is none of these"),
        (&["report", "--since", "9999-01-01"], "is after HEAD's commit"),
    ];
    for (args, says) in refused {
        let (code, out, err) = r.run(args);
        assert_eq!(code, 2, "{args:?}: {out}{err}");
        assert!(err.contains(says), "{args:?}: {err}");
        assert!(args[0] == "check" || args[0] == "baseline" || err.contains("30d, 12w"), "{err}");
    }
    assert!(!r.dir.join(BASELINE).exists());
}

#[test]
fn a_test_rewritten_with_each_change_of_its_subject_is_reported_as_following_the_code() {
    let t = |n: u32| format!("import {{ f }} from './a.ts';\nit('a', () => {{ expect(f()).toBe({n}); }});\n");
    let c = |n: u32| format!("export const f = () => {n};\n");
    let (r, start) = git_repo("follows", &[("src/a.ts", &c(1)), ("src/a.test.ts", &t(1))]);
    for n in 2..=4 {
        r.commit(&[("src/a.ts", &c(n)), ("src/a.test.ts", &t(n))]);
    }
    let (_, json, _) = r.run(&["report", "--base", &start, "--format", "json"]);
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    let want = serde_json::json!([{ "test": "src/a.test.ts", "subject": "src/a.ts", "commits": 3, "followed": 3 }]);
    assert_eq!(v["testFollowsCode"], want);
    let (_, out, _) = r.run(&["report", "--base", &start]);
    assert!(out.contains("      3/3 commits  src/a.test.ts  follows src/a.ts\n"), "{out}");
}

#[test]
fn base_changed_and_full_runs_judge_only_what_git_tracks_or_would() {
    let (r, start) = git_repo("ignored", &[(".gitignore", "gen/\n"), ("src/a.ts", &lines(2, "x"))]);
    r.write("src/b.ts", &lines(2, "y"));
    r.write("gen/client.ts", &lines(40, "g")); // what a build writes, never committed
    assert_eq!(r.code(&["check", "--base", &start]), 0);
    assert_eq!(r.code(&["check", "--changed"]), 0);
    assert_eq!(r.code(&["check"]), 0, "the full run skips it too (#123)");
}

fn branches(n: usize) -> String {
    let ifs: String = (0..n).map(|i| format!("  if (x === {i}) return {i};\n")).collect();
    format!("export function f(x) {{\n{ifs}  return -1;\n}}\n")
}

/// The files `report --base` names as having fallen in health (#39).
fn health_fell(r: &Repo, start: &str) -> Vec<String> {
    let (_, json, _) = r.run(&["report", "--base", start, "--format", "json"]);
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    let fell = v["findings"].as_array().unwrap().iter().filter(|f| f["rule"] == "health-fell");
    fell.map(|f| f["file"].as_str().unwrap().to_owned()).collect()
}

#[test]
fn base_a_touched_file_whose_health_fell_past_the_setting_fails_and_untouched_or_new_ones_do_not() {
    // The planted functions are copies of each other too: `duplication` is off
    // so the fall is complexity's alone.
    let config = |fall: &str| {
        format!("{{ \"checks\": {{ \"duplication\": false, \"complexity\": {{ \"maxComplexity\": 2{fall} }} }} }}\n")
    };
    let (r, start) = git_repo("health-fell", &[("src/a.js", &branches(1)), ("src/old.js", &branches(6))]);
    r.commit(&[(".tidemark/config.json", &config(", \"maxHealthFall\": 1")), ("src/new.js", &branches(6))]);
    r.write("src/a.js", &branches(5)); // 10 to 4.8: touched, and past the setting
    assert_eq!(health_fell(&r, &start), ["src/a.js"], "old.js is low but untouched, new.js has nothing to fall from");
    let (code, out, _) = r.run(&["check", "--base", &start]);
    assert_eq!(code, 1);
    assert!(out.contains("health fell from 10 to 4.8 since"), "{out}");
    r.write(".tidemark/config.json", &config(", \"maxHealthFall\": 6"));
    assert_eq!(health_fell(&r, &start), Vec::<String>::new(), "a fall within the setting");
    r.write(".tidemark/config.json", &config(""));
    assert_eq!(health_fell(&r, &start), Vec::<String>::new(), "off unless set");
}

fn sarif(rules: &[&str]) -> String {
    let results: Vec<serde_json::Value> = rules
        .iter()
        .map(|rule| {
            let at = serde_json::json!({ "artifactLocation": { "uri": "src/a.js" }, "region": { "startLine": 1 } });
            serde_json::json!({ "ruleId": rule, "level": "warning", "message": { "text": "m" }, "locations": [{ "physicalLocation": at }] })
        })
        .collect();
    let run = serde_json::json!({ "tool": { "driver": { "name": "lint", "rules": [] } }, "results": results });
    serde_json::json!({ "version": "2.1.0", "runs": [run] }).to_string()
}

#[test]
fn base_judges_an_imported_tool_by_the_baseline_committed_then() {
    let r = Repo::new("base-import");
    r.write("src/a.js", "export const a = 1;\n").write("tool.sarif", &sarif(&["old-rule"]));
    let before = r.init_git();
    assert_eq!(r.code(&["baseline", "--import", "tool.sarif"]), 0);
    let start = r.commit(&[]);
    r.commit(&[("tool.sarif", &sarif(&["old-rule", "new-rule"]))]);
    let (code, out, _) = r.run(&["check", "--base", &start, "--import", "tool.sarif"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("new-rule") && !out.contains("old-rule"), "{out}");
    r.commit(&[("tool.sarif", &sarif(&["old-rule"]))]);
    assert_eq!(r.code(&["check", "--base", &start, "--import", "tool.sarif"]), 0);
    assert_eq!(r.code(&["check", "--base", &before, "--import", "tool.sarif"]), 1, "no baseline then, so all is new");
}

// The agent hooks (#54).

fn project(name: &str) -> (Repo, String) {
    let r = Repo::new(name);
    r.write(".tidemark/config.json", "{ \"checks\": { \"size\": { \"maxFunctionLines\": 4 } } }\n");
    r.write("src/a.ts", "export const a = 1;\n");
    r.git(&["init", "-q", "-b", "main"]);
    assert_eq!(r.code(&["baseline"]), 0);
    let start = r.commit(&[]);
    (r, start)
}

fn hook(r: &Repo, kind: &str, input: &str, env: &[(&str, &str)]) -> (i32, String, String) {
    let root = r.dir.to_str().unwrap().to_owned();
    let mut all = vec![("CLAUDE_PROJECT_DIR", root.as_str())];
    all.extend(env);
    r.exec(&["hook", kind], input, &all)
}

#[test]
fn init_agent_hooks_writes_the_edit_and_stop_hooks_keeps_others_and_is_idempotent() {
    let r = Repo::new("agent-hooks");
    r.write(
        ".claude/settings.json",
        "{\"permissions\": {\"allow\": [\"Bash(cargo test)\"]}, \"hooks\": {\"PostToolUse\": [{\"matcher\": \"Bash\", \"hooks\": [{\"type\": \"command\", \"command\": \"echo hi\"}]}]}}",
    );
    let (code, out, err) = r.run(&["init", "--agent-hooks"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(!r.dir.join(".tidemark").exists(), "--agent-hooks writes the hooks only");
    let s: serde_json::Value = serde_json::from_str(&r.read(".claude/settings.json")).unwrap();
    assert_eq!(s["permissions"], serde_json::json!({ "allow": ["Bash(cargo test)"] }));
    assert_eq!(s["hooks"]["PostToolUse"][0]["hooks"][0]["command"], "echo hi");
    assert_eq!(s["hooks"]["PostToolUse"][1]["hooks"][0]["command"], "tidemark hook edit");
    assert_eq!(s["hooks"]["Stop"][0]["hooks"][0]["command"], "tidemark hook stop");
    let before = r.read(".claude/settings.json");
    assert_eq!(r.code(&["init", "--agent-hooks"]), 0);
    assert_eq!(r.read(".claude/settings.json"), before);
}

#[test]
fn hook_edit_hands_the_changed_files_findings_to_the_agent_and_passes_once_fixed() {
    let (r, _) = project("hook-edit");
    r.write("src/b.ts", LONG);
    let (code, out, err) = hook(&r, "edit", "{\"hook_event_name\": \"PostToolUse\", \"tool_name\": \"Write\"}", &[]);
    assert_eq!(code, 2, "{out}{err}");
    assert!(err.contains("tidemark: 1 to fix in 1 changed file"), "{err}");
    assert!(err.contains("src/b.ts:1  grow() is 9 code lines"), "{err}");
    assert_eq!(out, "");
    r.write("src/b.ts", "export const grow = (a) => a + 6;\n");
    assert_eq!(hook(&r, "edit", "", &[]).0, 0);
}

#[test]
fn hook_stop_blocks_once_and_lets_a_second_stop_through_for_the_person() {
    let (r, _) = project("hook-stop");
    r.write("src/b.ts", LONG);
    let (code, _, err) = hook(&r, "stop", "{\"stop_hook_active\": false}", &[]);
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("grow() is 9 code lines"), "{err}");
    let (code, _, err) = hook(&r, "stop", "{\"stop_hook_active\": true}", &[]);
    assert_eq!(code, 0, "{err}");
    assert!(err.contains("left for the person to decide"), "{err}");
}

#[test]
fn hook_stop_also_judges_against_tidemark_base() {
    let (r, start) = project("hook-base");
    r.write("src/b.ts", LONG);
    assert_eq!(r.code(&["baseline", "--accept-new"]), 0);
    r.commit(&[]);
    assert_eq!(hook(&r, "stop", "", &[]).0, 0);
    let (code, _, err) = hook(&r, "stop", "", &[("TIDEMARK_BASE", &start)]);
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("judged against the mark at"), "{err}");
}

#[test]
fn hooks_judge_the_worktree_the_agent_entered_and_not_the_first_checkout() {
    let (r, _) = project("hook-worktree");
    r.write(".tidemark/config.json", "{ \"documents\": { \"homes\": { \"files\": [\"docs/**\"] } } }\n");
    r.commit(&[]);
    r.git(&["worktree", "add", "-q", ".claude/worktrees/feat", "-b", "feat"]);
    let tree = r.dir.join(".claude/worktrees/feat");
    let input = |file: &str| {
        let file = tree.join(file);
        serde_json::json!({ "cwd": &tree, "tool_input": { "file_path": file } }).to_string()
    };
    assert_eq!(hook(&r, "edit", &input("src/b.ts"), &[]).0, 0, "clean");
    r.write(".claude/worktrees/feat/src/b.ts", "try { f(); } catch {}\n");
    for kind in ["edit", "stop"] {
        let (code, _, err) = hook(&r, kind, &input("src/b.ts"), &[]);
        assert_eq!(code, 2, "{kind}: {err}");
        assert!(err.contains("src/b.ts:1"), "{err}");
    }
    let (code, _, err) = hook(&r, "write", &input("NOTES.md"), &[]);
    assert_eq!((code, err.contains("not writing NOTES.md")), (2, true), "{err}");
    // The other way: the first checkout's faults are not the worktree's.
    r.write(".claude/worktrees/feat/src/b.ts", "export const b = 1;\n");
    r.write("src/c.ts", "try { f(); } catch {}\n");
    assert_eq!(hook(&r, "stop", &input("src/b.ts"), &[]).0, 0);
}

#[test]
fn hook_a_tidemark_that_cannot_run_is_the_persons_problem_not_a_loop_for_the_agent() {
    let r = clean("hook-no-git");
    let (code, _, err) = hook(&r, "edit", "", &[]);
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("not inside a git repository"), "{err}");
    assert_eq!(hook(&r, "nope", "", &[]).0, 1);
}

#[test]
fn health_is_report_only_in_json_and_text_and_adds_no_finding_baseline_entry_or_failure() {
    let r = Repo::new("health");
    let ifs: Vec<String> = (0..16).map(|i| format!("  if (a{i}) x();")).collect();
    r.write("src/t.ts", &format!("function tangled(a, b, c, d, e, f) {{\n{}\n}}\n", ifs.join("\n")));
    r.write(".tidemark/config.json", r#"{ "checks": { "complexity": { "maxParameters": 6, "maxComplexity": 16 } } }"#);
    assert_eq!(r.code(&["baseline"]), 0);
    // The one entry is complexity's own finding; the score below 10 adds nothing, and check passes.
    let baseline: serde_json::Value = serde_json::from_str(&r.read(BASELINE)).unwrap();
    let entries: Vec<&String> = baseline["entries"].as_object().unwrap().keys().collect();
    assert_eq!(entries, ["complexity|cyclomatic|src/t.ts|tangled"]);
    let (code, out, _) = r.run(&["check"]);
    assert_eq!(code, 0);
    assert!(!out.contains("health"), "{out}");
    let (code, out, _) = r.run(&["report", "--format", "json"]);
    assert_eq!(code, 0);
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    let checks: Vec<&str> = v["findings"].as_array().unwrap().iter().map(|f| f["check"].as_str().unwrap()).collect();
    assert_eq!(checks, ["complexity"]);
    assert_eq!(v["health"]["model"], "tidemark/health@2");
    let tangled = &v["health"]["files"][0]["functions"][0];
    assert_eq!(tangled["key"], "tangled");
    assert_eq!(tangled["deductions"][0]["rule"], "cyclomatic");
    assert_eq!(tangled["deductions"].as_array().unwrap().len(), 1);
    let (_, text, _) = r.run(&["report"]);
    let at = text.find("health (tidemark/health@2): mean 7.8 over 1 functions; report only\n").expect(&text);
    assert!(text[at..].contains("\n   7.8  src/t.ts:1 tangled()  — cyclomatic 17/16 −2.17\n"), "{text}");
}

#[test]
fn health_is_in_the_report_judged_against_a_commit_too() {
    let (r, start) = git_repo("health-base", &[("src/a.js", "export function a(x) {\n  return x + 1;\n}\n")]);
    let (_, out, _) = r.run(&["report", "--format", "json", "--base", &start]);
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["health"]["model"], "tidemark/health@2");
    assert_eq!(v["health"]["mean"].to_string(), "10");
}

#[test]
fn spec_folding_reports_a_folded_change_and_one_git_has_not_touched_for_stale_days() {
    let r = Repo::new("spec-folding");
    let requirement = "### Requirement: Invoices are numbered\nEvery invoice SHALL carry a number one greater than the last invoice of its workspace, and a number SHALL never be reused.\n";
    r.write(
        ".tidemark/config.json",
        r#"{"checks": {"spec-folding": {"staleDays": 30}},
            "documents": {"specs": ["specs/**/spec.md"],
                          "changes": {"dirs": ["changes/*"], "deltas": ["specs/**/spec.md"]}}}"#,
    );
    r.write("specs/billing/spec.md", &format!("# Billing\n\n{requirement}"));
    r.write("changes/folded/specs/billing/spec.md", &format!("## ADDED Requirements\n\n{requirement}"));
    r.write("changes/idle/proposal.md", "Why: one day, credit notes.");
    r.git(&["init", "-q", "-b", "main"]);
    let commit_on = |date: &str| {
        r.git(&["add", "-A"]);
        let out = Command::new("git")
            .args(["commit", "-q", "--allow-empty", "-m", "c"])
            .current_dir(&r.dir)
            .envs(GIT_ENV.iter().copied())
            .env("GIT_COMMITTER_DATE", date)
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    };
    commit_on("2026-01-01T00:00:00Z");
    r.write("changes/folded/tasks.md", "- [x] Number the invoices.");
    commit_on("2026-03-01T00:00:00Z");
    let (code, out, _) = r.run(&["report", "--format", "json"]);
    assert_eq!(code, 0);
    let json: serde_json::Value = serde_json::from_str(&out).unwrap();
    let mut found: Vec<(String, String)> = json["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["check"] == "spec-folding")
        .map(|f| (f["rule"].as_str().unwrap().to_owned(), f["key"].as_str().unwrap().to_owned()))
        .collect();
    found.sort();
    assert_eq!(
        found,
        [("folded".to_owned(), "changes/folded".to_owned()), ("stale".to_owned(), "changes/idle".to_owned())]
    );
    // Report-only: `check` does not fail on them.
    assert_eq!(r.code(&["check"]), 0);
}

#[test]
fn a_waiver_expires_by_the_date_of_head_not_the_clock() {
    let r = Repo::new("waiver-expiry");
    r.write(".tidemark/config.json", "{ \"checks\": { \"size\": { \"maxFunctionLines\": 4 } } }\n");
    r.git(&["init", "-q", "-b", "main"]);
    let commit_on = |until: &str, date: &str| {
        r.write("src/a.js", &format!("// tidemark: allow size until {until} a fixture that must stay long\n{LONG}"));
        r.git(&["add", "-A"]);
        let out = Command::new("git")
            .args(["commit", "-q", "-m", "c"])
            .current_dir(&r.dir)
            .envs(GIT_ENV.iter().copied())
            .env("GIT_COMMITTER_DATE", date)
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    };
    // Its last day: still waived.
    commit_on("2027-03-01", "2027-03-01T23:00:00Z");
    let (code, out, err) = r.run(&["check"]);
    assert_eq!(code, 0, "{out}{err}");
    // The day after: the finding is back, new against the mark, and says why.
    commit_on("2027-02-28", "2027-03-01T23:00:00Z");
    let (code, out, _) = r.run(&["check"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("the waiver expired: it ran until 2027-02-28"), "{out}");
}

// Strict mode (#87): debt paid but the mark not lowered fails `check`.

#[test]
fn strict_fails_while_an_entry_that_fell_is_still_recorded_and_plain_check_passes() {
    let r = Repo::new("strict");
    r.write(".tidemark/config.json", SIZE).write("src/big.js", &lines(30, "b"));
    assert_eq!(r.code(&["baseline"]), 0);
    r.write("src/big.js", &lines(20, "b"));
    let (code, out, _) = r.run(&["check"]);
    assert_eq!(code, 0, "off by default, as before: {out}");
    assert!(out.contains("1 baseline entries fell"), "{out}");
    let (code, out, _) = r.run(&["check", "--strict"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("FAIL (strict)") && out.contains("size|file|src/big.js|file"), "the entry is named: {out}");
    assert!(out.contains("(30 -> 20)") && out.contains("Run `tidemark baseline`"), "{out}");
    let (code, out, _) = r.run(&["check", "--strict", "--format", "markdown"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.starts_with("### Tidemark: FAIL") && out.contains(r"- size\|file\|src/big.js\|file"), "{out}");
    // `report` never fails, strict or not.
    assert_eq!(r.code(&["report", "--strict"]), 0);
    // The config says the same as the flag.
    r.write(
        ".tidemark/config.json",
        "{ \"checks\": { \"size\": { \"maxFileLines\": 5 } }, \"baseline\": { \"strict\": true } }\n",
    );
    assert_eq!(r.code(&["check"]), 1);
    // The fix is the one command, shrink-only: then strict passes, and new debt still fails.
    assert_eq!(r.code(&["baseline"]), 0);
    assert_eq!(r.code(&["check"]), 0);
    r.write("src/big.js", &lines(21, "b"));
    assert_eq!(r.code(&["check"]), 1);
}

#[test]
fn strict_fails_the_same_way_when_the_file_of_an_entry_was_deleted() {
    let r = broken("strict-deleted");
    assert_eq!(r.code(&["baseline"]), 0);
    std::fs::remove_file(r.dir.join("src/bad.js")).unwrap();
    assert_eq!(r.code(&["check"]), 0);
    let (code, out, _) = r.run(&["check", "--strict"]);
    assert_eq!(code, 1, "a deleted file's entry is not skipped: {out}");
    assert!(out.contains("parse|syntax|src/bad.js") && out.contains("(gone)"), "{out}");
    let (code, out, _) = r.run(&["check", "--strict", "--format", "json"]);
    assert_eq!(code, 1);
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["baselineFell"], 1, "{out}");
    assert_eq!(r.code(&["baseline"]), 0);
    assert_eq!(r.code(&["check", "--strict"]), 0);
}
