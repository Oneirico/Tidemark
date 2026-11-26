//! The tidemark itself: the debt a repository already had, recorded so that it
//! passes while anything NEW fails. A finding's key is line-independent
//! (check, rule, file and what was found — never the line number), so moving
//! code does not make old debt look new.
//!
//! Per key the baseline stores how many there were (`n`) and, for a measured
//! finding such as a file's length, the largest measure (`m`). A run fails a
//! key whose count rose or whose measure grew. The baseline may only fall:
//! rewriting it keeps, per key, the smaller of then and now — unless the
//! caller explicitly accepts new debt, which a reviewer then sees in the diff.
//!
//! FLOORS are the other direction (#18): a count that may not FALL — a test
//! file's number of tests. The baseline keeps the highest seen, and a run whose
//! count is below it gets a finding. Rewriting raises a floor automatically;
//! lowering one takes `--accept-new`, the same reviewed step as raising the mark.
//!
//! The file is parsed strictly (ADR-0003 §1): in the JavaScript a misspelt
//! count read as `undefined` and a `null` floor compared as 0, and both passed
//! debt the intact file failed. Here neither can be built.
use std::collections::BTreeMap;
use std::path::Path;

use crate::checks::finding::{BaselineState, Finding, Severity};
use crate::engine::Error;

pub const BASELINE_VERSION: u32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    /// How many findings the key had.
    pub n: u32,
    /// For a measured key, the largest measure.
    pub m: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Baseline {
    /// `check|rule|file|key` → entry.
    pub entries: BTreeMap<String, Entry>,
    /// `check|file|key` → a count that may not fall.
    pub floors: BTreeMap<String, u64>,
}

/// The file's shape. serde already refuses a fraction, a negative or a `null`
/// where an integer is due; what it would let through is closed here.
mod file {
    use std::collections::BTreeMap;
    use std::fmt;
    use std::marker::PhantomData;

    use serde::de::{Deserializer, Error as _, MapAccess, Visitor};
    use serde::{Deserialize, Serialize};

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    pub struct Read {
        #[allow(dead_code, reason = "checked before this parse, kept so the field is not unknown")]
        pub version: u32,
        #[serde(deserialize_with = "unique")]
        pub entries: BTreeMap<String, RawEntry>,
        #[serde(default, deserialize_with = "unique")]
        pub floors: BTreeMap<String, u64>,
    }

    #[derive(Deserialize, Serialize)]
    #[serde(deny_unknown_fields)]
    pub struct RawEntry {
        pub n: u32,
        // `default` alone would read `"m": null` as no measure, and an
        // unmeasured key never grows.
        #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
        pub m: Option<u64>,
    }

    #[derive(Serialize)]
    pub struct Write {
        pub version: u32,
        pub entries: BTreeMap<String, RawEntry>,
        #[serde(skip_serializing_if = "BTreeMap::is_empty")]
        pub floors: BTreeMap<String, u64>,
    }

    fn present<'de, D: Deserializer<'de>>(d: D) -> Result<Option<u64>, D::Error> {
        u64::deserialize(d).map(Some)
    }

    /// A map that refuses a repeated key: JSON readers keep the last, so a
    /// second copy of an entry would silently replace the first.
    fn unique<'de, D, V>(d: D) -> Result<BTreeMap<String, V>, D::Error>
    where
        D: Deserializer<'de>,
        V: Deserialize<'de>,
    {
        struct Unique<V>(PhantomData<V>);
        impl<'de, V: Deserialize<'de>> Visitor<'de> for Unique<V> {
            type Value = BTreeMap<String, V>;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str("an object") }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut out = BTreeMap::new();
                while let Some((k, v)) = map.next_entry::<String, V>()? {
                    if out.contains_key(&k) {
                        return Err(A::Error::custom(format!("duplicate key `{k}`")));
                    }
                    out.insert(k, v);
                }
                Ok(out)
            }
        }
        d.deserialize_map(Unique(PhantomData))
    }
}

/// None when there is no file. A file that is not exactly a version-2 baseline
/// (a missing count, an unknown field, a negative or fractional number) is an error.
pub fn read_baseline(path: &Path) -> Result<Option<Baseline>, Error> {
    let at = |m: String| Error::Baseline(format!("{}: {m}", path.display()));
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(at(e.to_string())),
    };
    let value: serde_json::Value = serde_json::from_str(&text).map_err(|e| at(e.to_string()))?;
    // The version first, so a file of another version is named as such rather
    // than as a list of fields this one does not know.
    match value.get("version") {
        Some(v) if v.as_u64() == Some(u64::from(BASELINE_VERSION)) => {}
        Some(v) if v.as_u64() == Some(1) => {
            return Err(at(format!(
                "baseline version 1 was written by the JavaScript Tidemark; this Tidemark reads version {BASELINE_VERSION}. \
                 Record it again: delete the file and run `tidemark baseline`"
            )));
        }
        Some(v) => return Err(at(format!("baseline version {v}, this Tidemark reads {BASELINE_VERSION}"))),
        None => return Err(at(format!("no baseline version; this Tidemark reads {BASELINE_VERSION}"))),
    }
    let read: file::Read = serde_json::from_str(&text).map_err(|e| at(e.to_string()))?;
    let mut entries = BTreeMap::new();
    for (k, e) in read.entries {
        if k.matches('|').count() < 3 {
            return Err(at(format!("entry `{k}` is not `check|rule|file|key`")));
        }
        if e.n == 0 {
            return Err(at(format!("entry `{k}` has n 0; an entry records at least one finding")));
        }
        entries.insert(k, Entry { n: e.n, m: e.m });
    }
    if let Some(k) = read.floors.keys().find(|k| k.matches('|').count() < 2) {
        return Err(at(format!("floor `{k}` is not `check|file|key`")));
    }
    Ok(Some(Baseline { entries, floors: read.floors }))
}

/// Sorted keys, two-space JSON, trailing newline; creates `.tidemark/`.
pub fn write_baseline(path: &Path, baseline: &Baseline) -> Result<(), Error> {
    let io = |m: String| Error::Io(format!("{}: {m}", path.display()));
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| io(e.to_string()))?;
    }
    let entries = baseline.entries.iter().map(|(k, e)| (k.clone(), file::RawEntry { n: e.n, m: e.m })).collect();
    let doc = file::Write { version: BASELINE_VERSION, entries, floors: baseline.floors.clone() };
    let mut text = serde_json::to_string_pretty(&doc).map_err(|e| io(e.to_string()))?;
    text.push('\n');
    std::fs::write(path, text).map_err(|e| io(e.to_string()))
}

/// The findings under one key, in run order.
struct Tally {
    n: u32,
    m: Option<u64>,
    at: Vec<usize>,
}

fn tally(findings: &[Finding]) -> BTreeMap<String, Tally> {
    let mut out: BTreeMap<String, Tally> = BTreeMap::new();
    for (i, f) in findings.iter().enumerate() {
        let t = out.entry(f.baseline_key()).or_insert(Tally { n: 0, m: None, at: Vec::new() });
        t.n = t.n.saturating_add(1);
        if let Some(measure) = f.measure {
            t.m = Some(t.m.map_or(measure, |m| m.max(measure)));
        }
        t.at.push(i);
    }
    out
}

/// Whether this run judged the key's check; one it skipped (`--only`) keeps its entries.
fn ran_check(key: &str, ran: Option<&[String]>) -> bool {
    let check = key.split('|').next().unwrap_or(key);
    ran.is_none_or(|r| r.iter().any(|c| c == check))
}

/// Set each finding's `baseline` state; return the keys of `was` that fell
/// (gone, fewer, or measuring less). `ran`: checks this run ran; entries of
/// others are left alone. None = every check ran.
///
/// Within a key the first `n` findings are inherited; the rest are new. When a
/// measured key grew, every finding under it is new — the growth is the news.
pub fn compare(findings: &mut [Finding], was: Option<&Baseline>, ran: Option<&[String]>) -> Vec<String> {
    let now = tally(findings);
    for (k, t) in &now {
        let entry = was.and_then(|b| b.entries.get(k));
        let grew = matches!((entry.and_then(|e| e.m), t.m), (Some(w), Some(m)) if m > w);
        for (i, &at) in t.at.iter().enumerate() {
            let inherited = entry.is_some_and(|e| !grew && i < e.n as usize);
            if let Some(f) = findings.get_mut(at) {
                f.baseline = Some(if inherited { BaselineState::Unchanged } else { BaselineState::New });
            }
        }
    }
    let Some(was) = was else { return Vec::new() };
    was.entries
        .iter()
        .filter(|(k, e)| ran_check(k, ran) && fell(e, now.get(*k)))
        .map(|(k, _)| k.clone())
        .collect()
}

/// An entry that is gone, holds fewer findings, or measures less than it did.
fn fell(was: &Entry, now: Option<&Tally>) -> bool {
    let Some(t) = now else { return true };
    t.n < was.n || matches!((was.m, t.m), (Some(w), Some(m)) if m < w)
}

/// The entries to write: shrink-only unless `accept_new`; no baseline records everything.
pub fn next_entries(findings: &[Finding], was: Option<&Baseline>, accept_new: bool, ran: Option<&[String]>) -> BTreeMap<String, Entry> {
    let now = tally(findings);
    // A run limited to some checks (`--only`) leaves the others' entries as they were.
    let skipped = was.into_iter().flat_map(|b| &b.entries).filter(|(k, _)| !ran_check(k, ran));
    let mut out: BTreeMap<String, Entry> = skipped.map(|(k, e)| (k.clone(), *e)).collect();
    for (k, t) in &now {
        let entry = was.and_then(|b| b.entries.get(k));
        if accept_new {
            // Some findings may not be accepted wholesale (a hidden bidi
            // character, a leaked secret: #19, #25): only a reasoned waiver on
            // the line clears them. Those above the mark stay above it.
            let inherited = entry.map_or(0, |e| e.n.min(t.n));
            let skip = entry.map_or(0, |e| e.n as usize);
            let rest = t.at.iter().skip(skip).filter(|&&i| findings.get(i).is_some_and(|f| !f.no_accept)).count();
            let n = inherited.saturating_add(u32::try_from(rest).unwrap_or(u32::MAX));
            if n > 0 {
                out.insert(k.clone(), Entry { n, m: t.m });
            }
        } else if was.is_none() {
            out.insert(k.clone(), Entry { n: t.n, m: t.m });
        } else if let Some(e) = entry {
            out.insert(k.clone(), Entry { n: e.n.min(t.n), m: min_defined(e.m, t.m) });
        }
    }
    out
}

fn min_defined(a: Option<u64>, b: Option<u64>) -> Option<u64> {
    a.zip(b).map(|(a, b)| a.min(b)).or(a).or(b)
}

/// A `fell` finding (state New) for every floor the run fell below; a missing measurement counts as 0.
pub fn compare_floors(now: &BTreeMap<String, u64>, was: Option<&Baseline>, ran: Option<&[String]>) -> Vec<Finding> {
    let Some(was) = was else { return Vec::new() };
    let mut out = Vec::new();
    for (k, &floor) in &was.floors {
        let value = now.get(k).copied().unwrap_or(0);
        if !ran_check(k, ran) || value >= floor {
            continue;
        }
        let mut parts = k.splitn(3, '|');
        let (check, file, rest) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""), parts.next().unwrap_or(""));
        let message = format!(
            "{rest} fell from {floor} to {value} — what was removed, and why? \
             (`tidemark baseline --accept-new` records it, in a reviewed diff)"
        );
        let mut f = Finding::new(check, "fell", Severity::Medium, file, 0, rest, &message);
        f.baseline = Some(BaselineState::New);
        out.push(f);
    }
    out
}

/// Floors to write: each rises to now; one falls only with `accept_new`.
pub fn next_floors(now: &BTreeMap<String, u64>, was: Option<&Baseline>, accept_new: bool, ran: Option<&[String]>) -> BTreeMap<String, u64> {
    let floors = was.map(|b| &b.floors);
    // A skipped check keeps its floors; without `accept_new` a vanished file
    // keeps its floor too, until the removal is accepted.
    let kept = floors.into_iter().flatten().filter(|(k, _)| !ran_check(k, ran) || !accept_new);
    let mut out: BTreeMap<String, u64> = kept.map(|(k, f)| (k.clone(), *f)).collect();
    for (k, &value) in now {
        let floor = floors.and_then(|f| f.get(k)).copied();
        let next = if accept_new { value } else { floor.map_or(value, |f| f.max(value)) };
        out.insert(k.clone(), next);
    }
    out
}

#[cfg(test)]
mod tests {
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
        fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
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

    fn f(check: &str, rule: &str, file: &str, key: &str) -> Finding { Finding::new(check, rule, Severity::Medium, file, 1, key, "m") }

    fn measured(m: u64) -> Finding { Finding { measure: Some(m), ..f("size", "file", "a.py", "file") } }

    fn fresh(findings: &mut [Finding], was: &Baseline) -> usize {
        compare(findings, Some(was), None);
        findings.iter().filter(|f| f.is_new()).count()
    }

    fn mark(findings: &[Finding]) -> Baseline { Baseline { entries: next_entries(findings, None, false, None), floors: BTreeMap::new() } }

    fn floors(pairs: &[(&str, u64)]) -> BTreeMap<String, u64> { pairs.iter().map(|(k, v)| ((*k).to_owned(), *v)).collect() }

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
        for bad in ["{}", r#"{"n": -1}"#, r#"{"n": 1.5}"#, r#"{"n": null}"#, r#"{"n": "1"}"#, r#"{"n": 0}"#, r#"{"n": 1, "m": null}"#, r#"{"n": 1, "m": 2.5}"#] {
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
        let path = tmp.with(r#"{"version": 2, "entries": {"size|file|a.py|file": {"n": 1, "m": 500}}, "floors": {"t|f.mjs|tests": 3}}"#);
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
        assert_eq!(two.map(|f| f.baseline), [Some(BaselineState::Unchanged), Some(BaselineState::New)], "the first n are inherited");
        assert_eq!(fresh(&mut before.clone(), &Baseline::default()), 1, "no entry: new");
    }

    #[test]
    fn a_measured_finding_that_grew_fails_one_that_shrank_lowers_the_mark() {
        let base = mark(&[measured(500)]);
        assert_eq!(fresh(&mut [measured(501)], &base), 1);
        let mut smaller = [measured(450)];
        assert_eq!(compare(&mut smaller, Some(&base), None), vec!["size|file|a.py|file".to_owned()]);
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
        assert_eq!(compare(&mut now, Some(&base), None), vec!["error-handling|broad|a.py|except".to_owned()]);
        let next = next_entries(&now, Some(&base), false, Some(&ran));
        assert!(next.contains_key("error-handling|broad|a.py|except"));
        assert!(!next_entries(&now, Some(&base), false, None).contains_key("error-handling|broad|a.py|except"));
    }

    #[test]
    fn a_no_accept_finding_is_not_recorded_by_accept_new_but_a_first_baseline_records_it() {
        let secret = Finding { no_accept: true, ..f("sarif:gitleaks", "aws", "a.ts", "k") };
        let base = mark(&[f("c", "r", "a.ts", "k")]);
        assert!(!next_entries(std::slice::from_ref(&secret), Some(&base), true, None).contains_key("sarif:gitleaks|aws|a.ts|k"));
        assert!(next_entries(std::slice::from_ref(&secret), None, true, None).is_empty());
        assert_eq!(next_entries(std::slice::from_ref(&secret), None, false, None).len(), 1, "adopting a tool records what it reports");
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
        assert_eq!((f.check.as_str(), f.rule.as_str(), f.file.as_str(), f.key.as_str(), f.line), ("test-count", "fell", "test/a.test.mjs", "tests", 0));
        assert_eq!((f.severity, f.baseline), (Severity::Medium, Some(BaselineState::New)));
        assert!(f.message.starts_with("tests fell from 2 to 1 — "), "{}", f.message);
        assert!(compare_floors(&floors(&[("test-count|test/a.test.mjs|tests", 2)]), Some(&was), None).is_empty());
        assert_eq!(compare_floors(&BTreeMap::new(), Some(&was), None).len(), 1, "a missing measurement counts as 0");
        assert!(compare_floors(&BTreeMap::new(), Some(&was), Some(&["size".to_owned()])).is_empty(), "a skipped check");
        assert!(compare_floors(&BTreeMap::new(), None, None).is_empty());
    }

    #[test]
    fn a_floor_rises_by_itself_and_falls_only_when_accepted() {
        let was = Baseline { entries: BTreeMap::new(), floors: floors(&[("t|a|tests", 2), ("t|gone|tests", 4), ("u|b|tests", 5)]) };
        let now = floors(&[("t|a|tests", 1), ("t|new|tests", 1)]);
        let ran = ["t".to_owned()];
        let kept = next_floors(&now, Some(&was), false, Some(&ran));
        assert_eq!(kept, floors(&[("t|a|tests", 2), ("t|gone|tests", 4), ("t|new|tests", 1), ("u|b|tests", 5)]), "a vanished file keeps its floor");
        let accepted = next_floors(&now, Some(&was), true, Some(&ran));
        assert_eq!(accepted, floors(&[("t|a|tests", 1), ("t|new|tests", 1), ("u|b|tests", 5)]), "a skipped check keeps its floors");
        assert_eq!(next_floors(&floors(&[("t|a|tests", 3)]), Some(&was), false, None)["t|a|tests"], 3);
        assert_eq!(next_floors(&now, None, false, None), now);
    }
}
