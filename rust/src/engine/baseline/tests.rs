use super::*;
use std::path::PathBuf;

/// A directory of its own, removed when the test ends, passed or not.
struct Tmp(PathBuf);
impl Tmp {
    fn new(tag: &str) -> Tmp {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("tidemark-baseline-{tag}-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Tmp(dir)
    }
    fn with(&self, text: &str) -> PathBuf {
        let path = self.0.join("baseline.json");
        std::fs::write(&path, text).unwrap();
        path
    }
}
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn err(text: &str) -> String {
    let tmp = Tmp::new("err");
    let path = tmp.with(text);
    match read_baseline(&path) {
        Err(Error::Baseline(m)) => {
            assert!(m.starts_with(&path.display().to_string()), "names the path: {m}");
            m
        }
        other => panic!("expected a baseline error for {text}, got {other:?}"),
    }
}

fn f(check: &str, rule: &str, file: &str, key: &str) -> Finding {
    Finding::new(check, rule, Severity::Medium, file, 1, key, "m")
}

fn measured(m: u64) -> Finding {
    Finding { measure: Some(m), ..f("size", "file", "a.py", "file") }
}

fn fresh(findings: &mut [Finding], was: &Baseline) -> usize {
    compare(findings, Some(was), None);
    findings.iter().filter(|f| f.is_new()).count()
}

fn mark(findings: &[Finding]) -> Baseline {
    Baseline { entries: next_entries(findings, None, false, None), floors: BTreeMap::new() }
}

fn floors(pairs: &[(&str, u64)]) -> BTreeMap<String, u64> {
    pairs.iter().map(|(k, v)| ((*k).to_owned(), *v)).collect()
}

// ADR-0003 §1, the first case: in the JavaScript this passed debt the intact file failed.
#[test]
fn a_misspelt_count_is_an_error_not_a_pass() {
    let m = err(r#"{"version": 2, "entries": {"escape-hatches|noqa|a.py|noqa": {"count": 1}}}"#);
    assert!(m.contains("count"), "{m}");
}

// ADR-0003 §1, the second case: `3 >= null` was true.
#[test]
fn a_null_floor_is_an_error_not_a_pass() {
    err(r#"{"version": 2, "entries": {}, "floors": {"test-count|t.mjs|tests": null}}"#);
}

#[test]
fn every_other_malformed_mark_is_an_error() {
    let entry = |e: &str| format!(r#"{{"version": 2, "entries": {{"c|r|a.ts|k": {e}}}}}"#);
    for bad in [
        "{}",
        r#"{"n": -1}"#,
        r#"{"n": 1.5}"#,
        r#"{"n": null}"#,
        r#"{"n": "1"}"#,
        r#"{"n": 0}"#,
        r#"{"n": 1, "m": null}"#,
        r#"{"n": 1, "m": 2.5}"#,
    ] {
        err(&entry(bad));
    }
    err(r#"{"version": 2, "entries": {}, "floors": {"t|f|k": -3}}"#);
    err(r#"{"version": 2, "entries": {}, "extra": 1}"#);
    err(r#"{"version": 2}"#);
    err(r#"{"version": 2, "entries": {"c|r|a.ts|k": {"n": 1}, "c|r|a.ts|k": {"n": 9}}}"#);
    err(r#"{"version": 2, "entries": {"c|r|k": {"n": 1}}}"#);
    err(r#"{"version": 2, "entries": {}, "floors": {"t|k": 1}}"#);
    err("{ not json");
    assert!(err(r#"{"entries": {}}"#).contains("no baseline version"));
    assert!(err(r#"{"version": 3, "entries": {}}"#).contains("baseline version 3, this Tidemark reads 2"));
}

#[test]
fn a_javascript_baseline_is_refused_with_the_way_to_record_it_again() {
    let m = err(r#"{"version": 1, "entries": {"c|r|a.ts|k": {"n": 1}}}"#);
    assert!(m.contains("JavaScript Tidemark") && m.contains("tidemark baseline"), "{m}");
}

#[test]
fn no_file_is_no_baseline_and_an_intact_one_reads() {
    let tmp = Tmp::new("read");
    assert_eq!(read_baseline(&tmp.0.join("missing.json")), Ok(None));
    let path = tmp.with(
        r#"{"version": 2, "entries": {"size|file|a.py|file": {"n": 1, "m": 500}}, "floors": {"t|f.mjs|tests": 3}}"#,
    );
    let b = read_baseline(&path).unwrap().unwrap();
    assert_eq!(b.entries["size|file|a.py|file"], Entry { n: 1, m: Some(500) });
    assert_eq!(b.floors["t|f.mjs|tests"], 3);
}

#[test]
fn written_sorted_two_space_with_a_trailing_newline_and_read_back() {
    let tmp = Tmp::new("write");
    let path = tmp.0.join(".tidemark").join("baseline.json");
    let mut b = Baseline::default();
    b.entries.insert("z|r|a|k".into(), Entry { n: 2, m: None });
    b.entries.insert("a|r|a|k".into(), Entry { n: 1, m: Some(7) });
    write_baseline(&path, &b).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    let want = "{\n  \"version\": 2,\n  \"entries\": {\n    \"a|r|a|k\": {\n      \"n\": 1,\n      \"m\": 7\n    },\n    \"z|r|a|k\": {\n      \"n\": 2\n    }\n  }\n}\n";
    assert_eq!(text, want, "no floors written when there are none");
    b.floors.insert("t|f|tests".into(), 3);
    write_baseline(&path, &b).unwrap();
    assert!(std::fs::read_to_string(&path).unwrap().contains("\"floors\": {\n    \"t|f|tests\": 3\n  }"));
    assert_eq!(read_baseline(&path).unwrap(), Some(b));
}

#[test]
fn inherited_findings_pass_a_new_one_fails_a_second_copy_of_a_known_one_fails() {
    let before = vec![f("c", "r", "a.ts", "k")];
    let base = mark(&before);
    assert_eq!(fresh(&mut before.clone(), &base), 0);
    assert_eq!(fresh(&mut [before[0].clone(), f("c", "r", "b.ts", "k")], &base), 1);
    let mut two = [before[0].clone(), f("c", "r", "a.ts", "k")];
    assert_eq!(fresh(&mut two, &base), 1);
    assert_eq!(
        two.map(|f| f.baseline),
        [Some(BaselineState::Unchanged), Some(BaselineState::New)],
        "the first n are inherited"
    );
    assert_eq!(fresh(&mut before.clone(), &Baseline::default()), 1, "no entry: new");
}

#[test]
fn a_measured_finding_that_grew_fails_one_that_shrank_lowers_the_mark() {
    let base = mark(&[measured(500)]);
    assert_eq!(fresh(&mut [measured(501)], &base), 1);
    let mut smaller = [measured(450)];
    assert_eq!(keys(compare(&mut smaller, Some(&base), None)), vec!["size|file|a.py|file".to_owned()]);
    assert!(!smaller[0].is_new());
    assert_eq!(next_entries(&smaller, Some(&base), false, None)["size|file|a.py|file"].m, Some(450));
    assert!(compare(&mut [measured(500)], Some(&base), None).is_empty(), "the same measure has not fallen");
}

#[test]
fn rewriting_only_shrinks_unless_new_debt_is_accepted_explicitly() {
    let base = mark(&[f("c", "r", "a.ts", "k")]);
    let now = [f("c", "r", "a.ts", "k"), f("c", "r", "new.ts", "k")];
    assert_eq!(next_entries(&now, Some(&base), false, None).keys().collect::<Vec<_>>(), ["c|r|a.ts|k"]);
    assert_eq!(next_entries(&now, Some(&base), true, None).len(), 2);
    assert!(next_entries(&[], Some(&base), false, None).is_empty());
    let three = [f("c", "r", "a.ts", "k"), f("c", "r", "a.ts", "k"), f("c", "r", "a.ts", "k")];
    assert_eq!(next_entries(&three, Some(&base), false, None)["c|r|a.ts|k"].n, 1, "a count does not rise by itself");
}

#[test]
fn a_run_limited_with_only_leaves_the_other_checks_entries_alone() {
    let base = mark(&[f("escape-hatches", "noqa", "a.py", "noqa"), f("error-handling", "broad", "a.py", "except")]);
    let ran = ["escape-hatches".to_owned()];
    let mut now = [f("escape-hatches", "noqa", "a.py", "noqa")];
    assert!(compare(&mut now, Some(&base), Some(&ran)).is_empty(), "a skipped check has not fallen");
    assert_eq!(keys(compare(&mut now, Some(&base), None)), vec!["error-handling|broad|a.py|except".to_owned()]);
    let next = next_entries(&now, Some(&base), false, Some(&ran));
    assert!(next.contains_key("error-handling|broad|a.py|except"));
    assert!(!next_entries(&now, Some(&base), false, None).contains_key("error-handling|broad|a.py|except"));
}

#[test]
fn a_no_accept_finding_is_not_recorded_by_accept_new_but_a_first_baseline_records_it() {
    let secret = Finding { no_accept: true, ..f("sarif:gitleaks", "aws", "a.ts", "k") };
    let base = mark(&[f("c", "r", "a.ts", "k")]);
    assert!(
        !next_entries(std::slice::from_ref(&secret), Some(&base), true, None).contains_key("sarif:gitleaks|aws|a.ts|k")
    );
    assert!(next_entries(std::slice::from_ref(&secret), None, true, None).is_empty());
    assert_eq!(
        next_entries(std::slice::from_ref(&secret), None, false, None).len(),
        1,
        "adopting a tool records what it reports"
    );
    let known = mark(std::slice::from_ref(&secret));
    let next = next_entries(&[secret.clone(), secret], Some(&known), true, None);
    assert_eq!(next["sarif:gitleaks|aws|a.ts|k"].n, 1, "a second copy stays above the mark");
}

#[test]
fn a_floor_fallen_below_is_a_finding_one_held_is_not() {
    let was = Baseline { entries: BTreeMap::new(), floors: floors(&[("test-count|test/a.test.mjs|tests", 2)]) };
    let fell = compare_floors(&floors(&[("test-count|test/a.test.mjs|tests", 1)]), Some(&was), None);
    assert_eq!(fell.len(), 1);
    let f = &fell[0];
    assert_eq!(
        (f.check.as_str(), f.rule.as_str(), f.file.as_str(), f.key.as_str(), f.line),
        ("test-count", "fell", "test/a.test.mjs", "tests", 0)
    );
    assert_eq!((f.severity, f.baseline), (Severity::Medium, Some(BaselineState::New)));
    assert!(f.message.starts_with("tests fell from 2 to 1 — "), "{}", f.message);
    assert!(compare_floors(&floors(&[("test-count|test/a.test.mjs|tests", 2)]), Some(&was), None).is_empty());
    assert_eq!(compare_floors(&BTreeMap::new(), Some(&was), None).len(), 1, "a missing measurement counts as 0");
    assert!(compare_floors(&BTreeMap::new(), Some(&was), Some(&["size".to_owned()])).is_empty(), "a skipped check");
    assert!(compare_floors(&BTreeMap::new(), None, None).is_empty());
}

#[test]
fn a_floor_rises_by_itself_and_falls_only_when_accepted() {
    let was = Baseline {
        entries: BTreeMap::new(),
        floors: floors(&[("t|a|tests", 2), ("t|gone|tests", 4), ("u|b|tests", 5)]),
    };
    let now = floors(&[("t|a|tests", 1), ("t|new|tests", 1)]);
    let ran = ["t".to_owned()];
    let kept = next_floors(&now, Some(&was), false, Some(&ran));
    assert_eq!(
        kept,
        floors(&[("t|a|tests", 2), ("t|gone|tests", 4), ("t|new|tests", 1), ("u|b|tests", 5)]),
        "a vanished file keeps its floor"
    );
    let accepted = next_floors(&now, Some(&was), true, Some(&ran));
    assert_eq!(
        accepted,
        floors(&[("t|a|tests", 1), ("t|new|tests", 1), ("u|b|tests", 5)]),
        "a skipped check keeps its floors"
    );
    assert_eq!(next_floors(&floors(&[("t|a|tests", 3)]), Some(&was), false, None)["t|a|tests"], 3);
    assert_eq!(next_floors(&now, None, false, None), now);
}

fn keys(fell: Vec<Fell>) -> Vec<String> {
    fell.into_iter().map(|f| f.key).collect()
}

#[test]
fn an_entry_that_fell_says_what_it_was_and_what_it_is() {
    let base =
        mark(&[f("c", "r", "a.ts", "k"), f("c", "r", "a.ts", "k"), f("c", "r", "b.ts", "k"), f("c", "r", "c.ts", "k")]);
    let mut now = [f("c", "r", "a.ts", "k"), f("c", "r", "c.ts", "k"), f("c", "r", "c.ts", "k")];
    let fell = compare(&mut now, Some(&base), None);
    let none = |n| Entry { n, m: None };
    assert_eq!(
        fell,
        vec![
            Fell { key: "c|r|a.ts|k".to_owned(), was: none(2), now: none(1) },
            Fell { key: "c|r|b.ts|k".to_owned(), was: none(1), now: none(0) },
        ],
        "c.ts rose, which is not falling"
    );
    let base = mark(&[measured(500)]);
    let fell = compare(&mut [measured(450)], Some(&base), None);
    assert_eq!((fell[0].was.m, fell[0].now.m, fell[0].now.n), (Some(500), Some(450), 1));
}
