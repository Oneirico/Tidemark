use std::path::PathBuf;

use serde_json::json;

use crate::engine::run::{RunOptions, RunResult, run_checks};
use crate::engine::{Error, coverage::Share};

pub(super) struct Repo(pub(super) PathBuf);
impl Repo {
    pub(super) fn new(files: &[(&str, &str)]) -> Repo {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("tidemark-coverage-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (rel, text) in files {
            let path = dir.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        Repo(std::path::absolute(dir).unwrap())
    }
    pub(super) fn write(&self, rel: &str, text: &str) {
        std::fs::write(self.0.join(rel), text).unwrap();
    }
    pub(super) fn run(&self, coverage: bool) -> Result<RunResult, Error> {
        let options = RunOptions { only: Some(Vec::new()), coverage, ..RunOptions::default() };
        run_checks(&self.0, &options)
    }
    pub(super) fn refused(&self) -> String {
        match self.run(true) {
            Err(Error::Coverage(m)) => m,
            Err(other) => panic!("expected a coverage error, got {other:?}"),
            Ok(_) => panic!("expected a coverage error, got a pass"),
        }
    }
}
impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

// parse: run by both layers. render: only end to end. save, and the callback
// inside it: by neither. lib/idle.js: named in `files`, in no LCOV.
const SOURCE: &str = "export function parse(x) {
  return x + 1;
}
export function render(x) {
  return x * 2;
}
export function save(x) {
  return [1].map((y) => {
    return y + x;
  });
}
";

const CONFIG: &str = r#"{"coverage": {
  "layers": {
    "unit": {"lcov": "coverage/unit.info"},
    "e2e": {"lcov": ["coverage/e2e.info"], "endToEnd": true}
  },
  "files": ["lib/**"]
}}"#;

fn fixture() -> Repo {
    let repo = Repo::new(&[
        (".tidemark/config.json", CONFIG),
        ("src/app.js", SOURCE),
        ("lib/idle.js", "export function idle() {\n  return 0;\n}\n"),
        ("test/app.test.js", "import { parse } from '../src/app.js';\nparse(1);\n"),
        (
            "coverage/unit.info",
            "TN:\nSF:src/app.js\nDA:2,3\nDA:5,0\nDA:8,0\nDA:9,0\nend_of_record\n\
             SF:test/app.test.js\nDA:1,1\nend_of_record\nSF:node_modules/x/index.js\nDA:1,1\nend_of_record\n",
        ),
    ]);
    // The browser's collector writes absolute paths; the unit runner relative ones.
    let abs = repo.0.join("src/app.js");
    repo.write("coverage/e2e.info", &format!("SF:{}\nDA:2,1\nDA:5,4\nDA:8,0\nDA:9,0\nend_of_record\n", abs.display()));
    repo
}

pub(super) fn found(run: &RunResult) -> Vec<(String, String, String)> {
    let mut out: Vec<_> = run.findings.iter().map(|f| (f.rule.clone(), f.file.clone(), f.key.clone())).collect();
    out.sort();
    out
}

pub(super) fn row(rule: &str, file: &str, key: &str) -> (String, String, String) {
    (rule.to_owned(), file.to_owned(), key.to_owned())
}

#[test]
fn two_layers_find_what_no_layer_runs_and_what_only_end_to_end_runs() {
    let run = fixture().run(true).unwrap();
    assert_eq!(
        found(&run),
        [
            row("end-to-end-only", "src/app.js", "render"),
            row("uncovered", "lib/idle.js", "idle"),
            row("uncovered", "src/app.js", "save"),
        ]
    );
    assert!(run.findings.iter().all(|f| f.check == "coverage"));
    assert!(run.ran.iter().any(|c| c == "coverage"));
    let render = run.findings.iter().find(|f| f.key == "render").unwrap();
    assert_eq!((render.line, render.message.as_str()), (4, "render() is run only end to end, by e2e"));
}

#[test]
fn shares_per_module_and_in_total() {
    let shares = fixture().run(true).unwrap().coverage.unwrap();
    let share = |lines, unit, e2e, uncovered, e2e_only| Share {
        lines,
        layers: [("unit".to_owned(), unit), ("e2e".to_owned(), e2e)].into(),
        uncovered,
        end_to_end_only: e2e_only,
    };
    // src: 4 lines counted, the unit layer ran 1, e2e 2 (one only it); lib: 3 lines of code, none run.
    assert_eq!(shares.modules["src"], share(4, 0.25, 0.5, 0.5, 0.25));
    assert_eq!(shares.modules["lib"], share(3, 0.0, 0.0, 1.0, 0.0));
    assert_eq!(shares.modules.len(), 2, "test files and other paths are no module's");
    assert_eq!(shares.total, share(7, 0.143, 0.286, 0.714, 0.143));
    let v = serde_json::to_value(&shares).unwrap();
    assert_eq!(
        v["layers"],
        json!([{"name": "e2e", "endToEnd": true, "perTest": false}, {"name": "unit", "endToEnd": false, "perTest": false}])
    );
    assert_eq!(v["modules"]["src"]["endToEndOnly"], json!(0.25));
}

#[test]
fn the_key_names_the_function_not_its_line() {
    let repo = fixture();
    let before = found(&repo.run(true).unwrap());
    repo.write("src/app.js", &format!("// moved down\n\n{SOURCE}"));
    let shift = |text: String| {
        text.lines()
            .map(|l| match l.strip_prefix("DA:").and_then(|r| r.split_once(',')) {
                Some((n, hits)) => format!("DA:{},{hits}", n.parse::<u32>().unwrap() + 2),
                None => l.to_owned(),
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    for layer in ["coverage/unit.info", "coverage/e2e.info"] {
        repo.write(layer, &shift(std::fs::read_to_string(repo.0.join(layer)).unwrap()));
    }
    assert_eq!(found(&repo.run(true).unwrap()), before);
}

#[test]
fn a_function_a_unit_layer_runs_is_no_finding_whatever_else_runs_it() {
    let repo = fixture();
    repo.write("coverage/unit.info", "SF:src/app.js\nDA:2,1\nDA:5,1\nDA:9,1\nend_of_record\n");
    repo.write(".tidemark/config.json", &CONFIG.replace(r#""files": ["lib/**"]"#, r#""files": []"#));
    assert_eq!(found(&repo.run(true).unwrap()), []);
}

#[test]
fn without_the_flag_nothing_is_read_and_coverage_does_not_run() {
    let repo = fixture();
    std::fs::remove_file(repo.0.join("coverage/e2e.info")).unwrap();
    let run = repo.run(false).unwrap();
    assert!(run.coverage.is_none() && !run.ran.iter().any(|c| c == "coverage"));
}

#[test]
fn a_missing_empty_or_foreign_file_is_an_error_not_a_pass() {
    let repo = fixture();
    std::fs::remove_file(repo.0.join("coverage/e2e.info")).unwrap();
    let m = repo.refused();
    assert!(m.starts_with("coverage.layers.e2e: coverage/e2e.info: "), "{m}");
    repo.write("coverage/e2e.info", "");
    assert!(repo.refused().contains("no SF record"));
    repo.write("coverage/e2e.info", "SF:/elsewhere/checkout/src/app.js\nDA:2,1\nend_of_record\n");
    assert!(repo.refused().contains("names no source file Tidemark reads"));
    repo.write("coverage/e2e.info", "SF:src/app.js\nDA:two,1\n");
    assert!(repo.refused().contains("line 2: DA is not <line>,<hits>"));
}

#[test]
fn the_flag_with_no_layers_configured_is_an_error() {
    let repo = Repo::new(&[("src/a.js", "export const a = 1;\n")]);
    assert!(repo.refused().contains("names no coverage.layers"));
}
