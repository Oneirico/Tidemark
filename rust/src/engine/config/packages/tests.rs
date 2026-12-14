use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};

use super::*;
use crate::engine::baseline::next_entries;
use crate::engine::config::load_config;
use crate::engine::run::{RunOptions, run_checks};

struct Repo(PathBuf);
impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn repo(files: &[(&str, &str)]) -> Repo {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let root = std::env::temp_dir().join(format!("tidemark-packages-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for (rel, text) in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    Repo(root)
}

fn refused(root: &Path) -> String {
    match load_config(root) {
        Err(Error::Config(m)) => m,
        other => panic!("expected a config error, got {other:?}"),
    }
}

// Five code lines, one function of five.
const SOURCE: &str = "export function f() {\n  const a = 1;\n  const b = 2;\n  return a + b;\n}\n";

/// `(file, rule)` of every `size` finding, sorted.
fn sizes(root: &Path, threads: usize) -> Vec<(String, String)> {
    let options = RunOptions {
        only: Some(vec!["size".to_owned()]),
        threads: NonZeroUsize::new(threads),
        ..RunOptions::default()
    };
    let run = run_checks(root, &options).unwrap();
    let mut out: Vec<(String, String)> = run.findings.into_iter().map(|f| (f.file, f.rule)).collect();
    out.sort();
    out
}

fn pair(file: &str, rule: &str) -> (String, String) {
    (file.to_owned(), rule.to_owned())
}

#[test]
fn a_package_overrides_the_root_for_its_own_files_only() {
    let r = repo(&[
        (
            ".tidemark/config.json",
            r#"{"packages": ["packages/*", "packages/api/legacy"], "checks": {"size": {"maxFileLines": 3}}}"#,
        ),
        ("packages/api/.tidemark/config.json", r#"{"checks": {"size": {"maxFileLines": 10}}}"#),
        // Nested: inherits the 10 from `packages/api`, and adds its own limit.
        ("packages/api/legacy/.tidemark/config.json", r#"{"checks": {"size": {"maxFunctionLines": 2}}}"#),
        ("packages/web/.tidemark/config.json", r#"{"checks": {"size": false}}"#),
        ("src/a.js", SOURCE),
        ("packages/api/b.js", SOURCE),
        ("packages/api/legacy/d.js", SOURCE),
        // Its name starts with `packages/api` but it is not under it: the root's.
        ("packages/api-gateway/c.js", SOURCE),
        ("packages/web/e.js", SOURCE),
    ]);
    let want = vec![
        pair("packages/api-gateway/c.js", "file"),
        pair("packages/api/legacy/d.js", "function"),
        pair("src/a.js", "file"),
    ];
    assert_eq!(sizes(&r.0, 1), want);
    // Chunked over threads, the parts say the same.
    assert_eq!(sizes(&r.0, 4), want);
}

#[test]
fn a_check_off_at_the_root_runs_only_where_a_package_turns_it_on() {
    let r = repo(&[
        (".tidemark/config.json", r#"{"packages": ["pkg"], "checks": {"size": false}}"#),
        ("pkg/.tidemark/config.json", r#"{"checks": {"size": {"maxFileLines": 3}}}"#),
        ("a.js", SOURCE),
        ("pkg/b.js", SOURCE),
    ]);
    assert_eq!(sizes(&r.0, 1), vec![pair("pkg/b.js", "file")]);
}

#[test]
fn a_single_config_repository_is_untouched_by_an_unlisted_package_config() {
    let files = [(".tidemark/config.json", r#"{"checks": {"size": {"maxFileLines": 3}}}"#), ("pkg/a.js", SOURCE)];
    let plain = repo(&files);
    let mut with = files.to_vec();
    with.push(("pkg/.tidemark/config.json", r#"{"checks": {"size": false}}"#));
    let nested = repo(&with);
    // Without `packages`, a folder's own config is not read: same config, same findings, same baseline.
    assert_eq!(load_config(&nested.0).unwrap(), load_config(&plain.0).unwrap());
    assert!(load_config(&plain.0).unwrap().packages.is_empty());
    let run = |root: &Path| run_checks(root, &RunOptions::default()).unwrap();
    let (a, b) = (run(&plain.0), run(&nested.0));
    let baseline = |r: &crate::engine::run::RunResult| next_entries(&r.findings, None, false, None);
    assert_eq!(baseline(&a), baseline(&b));
    assert!(baseline(&a).contains_key("size|file|pkg/a.js|file"), "keys keep their shape");
}

#[test]
fn settings_inherit_by_name_and_exclude_adds() {
    let r = repo(&[
        (
            ".tidemark/config.json",
            r#"{"packages": ["p"], "checks": {"size": {"maxFileLines": 3, "exclude": ["gen/**"]}}}"#,
        ),
        ("p/.tidemark/config.json", r#"{"checks": {"size": {"maxFunctionLines": 9, "exclude": ["p/old/**"]}}}"#),
    ]);
    let c = load_config(&r.0).unwrap();
    let CheckSetting::On { exclude, settings } = c.check_at("size", "p/x.js") else { panic!("off") };
    assert_eq!(exclude, vec!["gen/**".to_owned(), "p/old/**".to_owned()]);
    assert_eq!(settings.get("maxFileLines"), Some(&Value::from(3)));
    assert_eq!(settings.get("maxFunctionLines"), Some(&Value::from(9)));
    // The nearest file outside keeps the root's.
    assert_eq!(c.check_at("size", "px.js"), c.check("size"));
    assert_eq!(c.check_at("size", "p-x/a.js"), c.check("size"));
}

#[test]
fn a_package_may_not_set_what_only_the_root_does() {
    let r = repo(&[
        (".tidemark/config.json", r#"{"packages": ["p"]}"#),
        (
            "p/.tidemark/config.json",
            r#"{"exclude": ["x/**"], "packages": [], "chekcs": {}, "checks": {"cycles": false, "size": {"maxFileLines": 0}, "complexity": {"mode": "report-only"}, "nope": true}}"#,
        ),
    ]);
    let m = refused(&r.0);
    for want in [
        "p/.tidemark/config.json:",
        "  exclude: only the root config sets it",
        "  packages: only the root config sets it",
        "  chekcs: unknown setting",
        "  checks.cycles: reads across files, so only the root config sets it",
        "  checks.size.maxFileLines",
        // Report-only is the repository's decision about a check (#91), not a package's.
        "  checks.complexity.mode: only the root config sets it",
        "  checks.nope: unknown check",
    ] {
        assert!(m.contains(want), "{want}: {m}");
    }
}

#[test]
fn a_package_folder_must_exist_and_stay_below_the_root() {
    let r = repo(&[
        (".tidemark/config.json", r#"{"packages": ["nope", "../up", "a/**", "", "./p", "q/*"]}"#),
        ("q/x/a.js", SOURCE),
    ]);
    let m = refused(&r.0);
    assert!(m.starts_with(".tidemark/config.json:"), "{m}");
    assert!(m.contains("packages[0]: no folder it names holds .tidemark/config.json"), "{m}");
    for i in 1..=4 {
        assert!(m.contains(&format!("packages[{i}]: must be a folder below the root")), "{i}: {m}");
    }
    // A glob that matches folders, none with a config, is as wrong as a misspelt name.
    assert!(m.contains("packages[5]: no folder"), "{m}");
    let r = repo(&[(".tidemark/config.json", r#"{"packages": "p"}"#)]);
    assert!(refused(&r.0).contains("packages: must be an array"));
}

#[test]
fn a_broken_package_config_names_its_file() {
    let r = repo(&[(".tidemark/config.json", r#"{"packages": ["p/"]}"#), ("p/.tidemark/config.json", "{ nope")]);
    assert!(refused(&r.0).starts_with("p/.tidemark/config.json: "));
}
