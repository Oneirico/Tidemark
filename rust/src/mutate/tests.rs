use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use super::*;

fn cmd(tests: &[&str], cwd: Option<&str>, run: &[&str], timeout: Option<f64>) -> MutateCommand {
    MutateCommand {
        tests: tests.iter().map(|s| (*s).to_owned()).collect(),
        run: run.iter().map(|s| (*s).to_owned()).collect(),
        cwd: cwd.map(str::to_owned),
        timeout,
    }
}

#[test]
fn command_for_takes_the_first_match_with_file_relative_to_its_cwd() {
    let commands = [
        cmd(&["svc/test/**"], Some("svc"), &["npx", "tsx", "--test", "{file}"], Some(60.0)),
        cmd(&["**/test_*.py"], None, &["pytest", "{file}"], None),
    ];
    let argv = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    assert_eq!(
        command_for("svc/test/a.test.ts", &commands),
        Some((argv(&["npx", "tsx", "--test", "test/a.test.ts"]), "svc".to_owned(), Duration::from_secs(60)))
    );
    assert_eq!(
        command_for("pkg/tests/test_a.py", &commands),
        Some((argv(&["pytest", "pkg/tests/test_a.py"]), ".".to_owned(), Duration::from_secs(300)))
    );
    assert_eq!(command_for("other/a.test.ts", &commands), None);
}

#[test]
fn relative_climbs_out_of_the_cwd_when_the_test_is_elsewhere() {
    assert_eq!(relative("svc", "svc/test/a.ts"), "test/a.ts");
    assert_eq!(relative("svc/api", "pkg/x.ts"), "../../pkg/x.ts");
    assert_eq!(relative(".", "pkg/x.ts"), "pkg/x.ts");
}

fn mutant(line: usize, original: &str) -> Mutant {
    Mutant {
        test: "test/pin.test.mjs".to_owned(),
        target: "src/gate.mjs".to_owned(),
        line,
        op: "guard".to_owned(),
        original: original.to_owned(),
        text: format!("if (false) {}", original.trim()),
    }
}

#[test]
fn a_survivors_key_names_target_operator_and_line_text_never_its_number() {
    let f = survivor_finding(&mutant(2, "  await assertAllowed(req);"));
    assert_eq!(f.baseline_key(), "mutation|survived|test/pin.test.mjs|src/gate.mjs guard await assertAllowed(req);");
    assert_eq!(survivor_finding(&mutant(9, "await assertAllowed(req);")).baseline_key(), f.baseline_key());
    assert_ne!(survivor_finding(&mutant(2, "await other(req);")).baseline_key(), f.baseline_key());
}

#[test]
fn the_survival_rate_leaves_out_invalid_mutants() {
    let done = |result| Done { mutant: mutant(1, "x"), result, ms: 0, tail: None, baseline: None };
    let ran = Ran {
        mutants: vec![done(Fate::Survived), done(Fate::Killed), done(Fate::Killed), done(Fate::Invalid)],
        skipped: vec![Skipped { test: "t".to_owned(), reason: "r".to_owned() }],
    };
    let s = summary(&ran);
    assert_eq!((s.killed, s.survived, s.invalid, s.skipped_tests, s.survival_rate), (2, 1, 1, 1, 0.333));
    assert_eq!(summary(&Ran { mutants: vec![done(Fate::Invalid)], skipped: Vec::new() }).survival_rate, 0.0);
}

#[test]
fn a_failure_the_language_refused_to_load_is_invalid_not_killed() {
    let outcome = |exit, output: &str| process::Outcome { exit, ms: 0, output: output.to_owned(), error: None };
    assert_eq!(fate(&outcome(process::Exit::Fail, "SyntaxError: Unexpected token")), Fate::Invalid);
    let go = "./gate.go:9:1: missing return\nFAIL\tm/gate [build failed]";
    assert_eq!(fate(&outcome(process::Exit::Fail, go)), Fate::Invalid);
    assert_eq!(fate(&outcome(process::Exit::Fail, "--- FAIL: TestAllow\nFAIL\tm/gate\t0.01s")), Fate::Killed);
    assert_eq!(fate(&outcome(process::Exit::Fail, "AssertionError: denied")), Fate::Killed);
    assert_eq!(fate(&outcome(process::Exit::Timeout, "SyntaxError")), Fate::Killed);
    assert_eq!(fate(&outcome(process::Exit::Pass, "")), Fate::Survived);
}

struct Repo(PathBuf);
impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn repo(files: &[(&str, &str)]) -> Repo {
    static N: AtomicU32 = AtomicU32::new(0);
    let root =
        std::env::temp_dir().join(format!("tidemark-plan-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
    let _ = std::fs::remove_dir_all(&root);
    for (rel, body) in files {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, body).unwrap();
    }
    Repo(root)
}

#[test]
fn plan_reads_a_whole_assertion_and_plants_under_runtime_targets_only() {
    let gate = "export function lookup(req) {\n  assertAllowed(req);\n  return req.id;\n}\n";
    // The regex sits on the assertion's second line.
    let test = "import { readFileSync } from \"node:fs\";\nconst src = readFileSync(\"src/gate.js\", \"utf8\");\n\
                test(\"x\", () => {\n  assert.match(\n    src,\n    /assertAllowed\\(req\\);/,\n  );\n});\n\
                test(\"y\", () => { assert.match(readFileSync(\"test/helper.js\", \"utf8\"), /helper_text/); });\n";
    let r = repo(&[("src/gate.js", gate), ("test/gate.test.js", test), ("test/helper.js", "helper_text();\n")]);
    let p = plan(&r.0, None).unwrap();
    let got: Vec<String> = p.mutants.iter().map(|m| format!("{}:{} {}", m.target, m.line, m.text.trim())).collect();
    assert_eq!(got, ["src/gate.js:2 if (false) assertAllowed(req);"]);
    assert_eq!(p.planned, 1);
    assert!(plan(&r.0, Some(&["other/**".to_owned()])).unwrap().mutants.is_empty());
}
