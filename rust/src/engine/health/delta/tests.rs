// The health delta (#39): a touched file that falls past the setting is a
// finding above the mark; an untouched file, a new file and a fall within the
// setting are not. End to end over git in tests/cli.rs.
use super::*;
use crate::checks::Measures;
use crate::engine::config::load_config;
use crate::engine::health::{FunctionHealth, Limits};

fn function(key: &str, score: f64, lines: u64) -> FunctionHealth {
    FunctionHealth {
        key: key.to_owned(),
        owner: None,
        line: 1,
        lines,
        score,
        deductions: Vec::new(),
        measures: Measures::default(),
    }
}

fn file(path: &str, mean: f64) -> FileHealth {
    FileHealth { file: path.to_owned(), min: mean, mean, functions: vec![function("f", mean, 10)] }
}

fn health(files: Vec<FileHealth>) -> Health {
    Health { model: super::super::MODEL, limits: Limits::default(), mean: 10.0, functions: files.len(), files }
}

fn set(paths: &[&str]) -> BTreeSet<String> {
    paths.iter().map(|p| (*p).to_owned()).collect()
}

#[test]
fn a_touched_file_whose_health_falls_past_the_setting_is_a_new_finding() {
    let was = health(vec![file("a.ts", 9.0)]);
    let now = health(vec![file("a.ts", 6.0)]);
    let got = fallen(&now, &was, &set(&["a.ts"]), 1.0, "abc1234567");
    assert_eq!(got.len(), 1);
    let f = &got[0];
    assert_eq!(
        (f.check.as_str(), f.rule.as_str(), f.file.as_str(), f.key.as_str()),
        ("complexity", RULE, "a.ts", "health")
    );
    assert!(f.is_new(), "a fall gates");
    assert!(f.message.contains("health fell from 9 to 6 since abc1234567"), "{}", f.message);
    assert!(f.message.contains("complexity.maxHealthFall 1"), "{}", f.message);
    assert!(f.message.contains("lowest f() at 6"), "{}", f.message);
}

#[test]
fn an_untouched_file_a_new_file_and_a_fall_within_the_setting_pass() {
    let was = health(vec![file("old.ts", 9.0), file("within.ts", 9.0), file("edge.ts", 8.5)]);
    let now = health(vec![file("old.ts", 5.0), file("within.ts", 8.2), file("edge.ts", 7.5), file("new.ts", 2.0)]);
    let touched = set(&["within.ts", "edge.ts", "new.ts"]);
    // old.ts fell but the change did not touch it; new.ts had no health to fall
    // from; within.ts fell 0.8 and edge.ts exactly 1, neither more than 1.
    assert_eq!(fallen(&now, &was, &touched, 1.0, "c"), []);
    // A file that rose is not a fall, however far.
    assert_eq!(fallen(&was, &now, &touched, 1.0, "c"), []);
}

fn root_with(config: &str) -> std::path::PathBuf {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let root = std::env::temp_dir().join(format!("tidemark-delta-{}-{n}", std::process::id()));
    std::fs::create_dir_all(root.join(".tidemark")).unwrap();
    std::fs::write(root.join(".tidemark/config.json"), config).unwrap();
    root
}

#[test]
fn the_setting_is_off_unless_given_and_must_be_a_fall_the_score_can_take() {
    let read = |config: &str| {
        let root = root_with(config);
        let got = load_config(&root).map(|c| max_fall(&c)).map_err(|e| e.to_string());
        let _ = std::fs::remove_dir_all(&root);
        got
    };
    assert_eq!(read("{}"), Ok(None));
    assert_eq!(read(r#"{ "checks": { "complexity": { "maxHealthFall": 1.5 } } }"#), Ok(Some(1.5)));
    assert_eq!(read(r#"{ "checks": { "complexity": false } }"#), Ok(None));
    for bad in ["0", "-1", "10", "\"1\""] {
        let err = read(&format!(r#"{{ "checks": {{ "complexity": {{ "maxHealthFall": {bad} }} }} }}"#)).unwrap_err();
        assert!(err.contains("maxHealthFall: must be a number over 0 and at most 9"), "{bad}: {err}");
    }
}
