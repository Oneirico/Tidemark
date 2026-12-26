//! The JSON scorecard. Its shape and field names are what other tools read
//! (Oneirico's own among them): a change here is a change to their input.
use std::collections::BTreeMap;

use serde::Serialize;

use super::{
    Changed, Counts, Coupling, Follows, HotWindow, Hotspot, Mark, Records, Renamed, View, counts, sorted, summary,
    total_waived,
};
use crate::checks::dependencies::{NewDependency, new_dependencies_of};
use crate::checks::finding::Finding;
use crate::engine::baseline::{Entry, Fell};
use crate::engine::config::{BASELINE_FILE, CONFIG_DIR};
use crate::engine::coverage::Shares;
use crate::engine::health::Health;
use crate::engine::inventory::{FileEntry, inventory};
use crate::engine::run::waiver_rates;

/// The report's shape. A field added keeps the number; one removed, renamed
/// or given another meaning raises it.
pub const FORMAT: &str = "tidemark/report@1";

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum MarkOut<'a> {
    Baseline {
        path: String,
    },
    Commit {
        commit: &'a str,
        #[serde(rename = "ref")]
        reference: &'a str,
    },
}

fn mark_of(mark: Mark) -> MarkOut {
    match mark {
        Mark::Baseline => MarkOut::Baseline { path: format!("{CONFIG_DIR}/{BASELINE_FILE}") },
        Mark::Commit { commit, reference } => MarkOut::Commit { commit, reference },
    }
}

#[derive(Serialize)]
struct Tally {
    high: usize,
    medium: usize,
    low: usize,
    new: usize,
}

impl Tally {
    fn of(c: Counts, new: usize) -> Tally {
        Tally { high: c.high, medium: c.medium, low: c.low, new }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Rule {
    findings: u32,
    waived: u32,
    waiver_rate: serde_json::Value,
}

/// Per check, in the order the checks ran rather than by name.
struct InRunOrder<'a>(Vec<(&'a str, Tally)>);

impl Serialize for InRunOrder<'_> {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_map(self.0.iter().map(|(k, v)| (k, v)))
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Scorecard<'a> {
    tool: &'static str,
    /// The name and version of this shape (#194): a reader checks it.
    format: &'static str,
    /// The version of Tidemark that wrote it.
    tidemark: &'a str,
    root: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    commit: Option<&'a str>,
    files: usize,
    mark: MarkOut<'a>,
    summary: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    changed: Option<Changed<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    hotspots: Option<&'a [Hotspot]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    hotspots_window: Option<HotWindow<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    change_coupling: Option<&'a Coupling>,
    #[serde(skip_serializing_if = "Option::is_none")]
    test_follows_code: Option<&'a [Follows]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    decision_records: Option<&'a Records>,
    checks: InRunOrder<'a>,
    totals: Tally,
    waived: u64,
    rules: BTreeMap<String, Rule>,
    baseline_fell: usize,
    /// Which entries fell, from what to what (#143): a consumer counts fixes by it.
    baseline_fell_entries: Vec<FellEntry<'a>>,
    findings: Vec<&'a Finding>,
    /// The direct dependencies above the mark (#86), when `dependencies` ran:
    /// what the Action asks the registries about.
    #[serde(skip_serializing_if = "Option::is_none")]
    new_dependencies: Option<Vec<NewDependency<'a>>>,
    /// `tidemark/health@2` (docs/health.md), other tools' input.
    #[serde(skip_serializing_if = "Option::is_none")]
    health: Option<&'a Health>,
    /// `--coverage` (#92): per module, the share of lines each test layer ran.
    #[serde(skip_serializing_if = "Option::is_none")]
    coverage: Option<&'a Shares>,
    /// Every file the run read, with its code lines (#70).
    #[serde(skip_serializing_if = "Option::is_none")]
    inventory: Option<Vec<FileEntry<'a>>>,
    /// The renames behind some of the new findings (#176).
    #[serde(skip_serializing_if = "Option::is_none")]
    renames: Option<&'a Renamed>,
}

#[derive(Serialize)]
struct FellEntry<'a> {
    key: &'a str,
    was: Count<'a>,
    now: Count<'a>,
}

/// An entry's count, its measure when the key is measured, and each finding's
/// when they differ: a smaller one that fell shows nowhere else (#180).
#[derive(Serialize)]
struct Count<'a> {
    n: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    m: Option<u64>,
    #[serde(skip_serializing_if = "<[u64]>::is_empty")]
    ms: &'a [u64],
}

impl<'a> From<&'a Entry> for Count<'a> {
    fn from(e: &'a Entry) -> Count<'a> {
        Count { n: e.n, m: e.m, ms: &e.ms }
    }
}

impl<'a> FellEntry<'a> {
    fn of(f: &'a Fell) -> FellEntry<'a> {
        FellEntry { key: &f.key, was: (&f.was).into(), now: (&f.now).into() }
    }
}

/// A whole rate (0, 1) is written as an integer, as the JavaScript wrote it.
fn rate(r: f64) -> serde_json::Value {
    if r.fract() == 0.0 { serde_json::Value::from(r as i64) } else { serde_json::Value::from(r) }
}

pub fn json(view: &View) -> String {
    let fresh = view.fresh();
    let checks = view
        .ran
        .iter()
        .map(|id| {
            let mine = counts(view.findings.iter().filter(|f| f.check == *id));
            (id.as_str(), Tally::of(mine, fresh.iter().filter(|f| f.check == *id).count()))
        })
        .collect();
    let rules = waiver_rates(view.findings, view.waived)
        .into_iter()
        .map(|(id, r)| (id, Rule { findings: r.findings, waived: r.waived, waiver_rate: rate(r.waiver_rate) }))
        .collect();
    let card = Scorecard {
        tool: "tidemark",
        format: FORMAT,
        tidemark: view.version,
        root: view.root,
        commit: view.commit,
        files: view.files,
        mark: mark_of(view.mark),
        summary: summary(view),
        changed: view.changed,
        hotspots: view.hotspots,
        hotspots_window: view.hotspots_window,
        change_coupling: view.coupling,
        test_follows_code: view.follows,
        decision_records: view.records,
        checks: InRunOrder(checks),
        totals: Tally::of(counts(view.findings), fresh.len()),
        waived: total_waived(view.waived),
        rules,
        baseline_fell: view.shrunk.len(),
        baseline_fell_entries: view.shrunk.iter().map(FellEntry::of).collect(),
        findings: sorted(view.findings),
        new_dependencies: view.ran.iter().any(|c| c == "dependencies").then(|| new_dependencies_of(view.findings)),
        health: view.health,
        coverage: view.coverage,
        inventory: view.inventory.map(inventory),
        renames: view.renamed,
    };
    // Serialising plain structs of strings and numbers cannot fail; an empty
    // object would still be valid JSON if it somehow did.
    serde_json::to_string_pretty(&card).unwrap_or_else(|_| "{}".to_owned()) + "\n"
}

#[cfg(test)]
mod tests {
    use super::super::fixture::{finding, view};
    use super::*;
    use crate::checks::finding::Severity;

    #[test]
    fn new_dependencies_are_listed_only_when_dependencies_ran() {
        let mut dep = finding(Severity::Low, "go.mod", 0, true);
        (dep.check, dep.rule, dep.key, dep.advisory) =
            ("dependencies".into(), "new-dependency".into(), "github.com/lib/pq".into(), true);
        let fs = [dep, finding(Severity::High, "a.js", 2, true)];
        let waived = BTreeMap::new();
        let ran = vec!["parse".to_owned()];
        let without: serde_json::Value = serde_json::from_str(&json(&view(&fs, &ran, &waived, false))).unwrap();
        assert!(without.get("newDependencies").is_none());
        let ran = vec!["parse".to_owned(), "dependencies".to_owned()];
        let with: serde_json::Value = serde_json::from_str(&json(&view(&fs, &ran, &waived, false))).unwrap();
        let want = serde_json::json!([{ "name": "github.com/lib/pq", "manifest": "go.mod", "ecosystem": "Go" }]);
        assert_eq!(with["newDependencies"], want);
    }

    #[test]
    fn keeps_the_scorecard_shape() {
        let fs = [finding(Severity::Low, "b.js", 0, false), finding(Severity::High, "a.js", 2, true)];
        let ran = vec!["parse".to_owned(), "waivers".to_owned()];
        let waived = BTreeMap::from([("parse/syntax".to_owned(), 2)]);
        let out = json(&view(&fs, &ran, &waived, false));
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        let keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
        for k in [
            "tool",
            "root",
            "files",
            "mark",
            "summary",
            "checks",
            "totals",
            "waived",
            "rules",
            "baselineFell",
            "baselineFellEntries",
            "findings",
        ] {
            assert!(keys.contains(&k), "missing {k}");
        }
        assert_eq!(v["mark"], serde_json::json!({ "kind": "baseline", "path": ".tidemark/baseline.json" }));
        assert_eq!(v["checks"]["parse"], serde_json::json!({ "high": 1, "medium": 0, "low": 1, "new": 1 }));
        assert_eq!(v["checks"]["waivers"]["new"], 0);
        assert_eq!(v["totals"]["new"], 1);
        assert_eq!(v["waived"], 2);
        assert_eq!(v["rules"]["parse/syntax"], serde_json::json!({ "findings": 2, "waived": 2, "waiverRate": 0.5 }));
        assert_eq!(v["findings"][0]["file"], "a.js");
        assert_eq!(v["findings"][0]["baseline"], "new");
        assert_eq!(v["findings"][0]["scope"], "runtime");
        assert!(out.ends_with("}\n"));
    }

    #[test]
    fn a_commit_mark_names_it_and_changed_and_hotspots_appear_only_when_given() {
        let fs = [finding(Severity::High, "a.js", 2, true)];
        let ran = vec!["parse".to_owned(), "waivers".to_owned()];
        let waived = BTreeMap::new();
        let plain: serde_json::Value = serde_json::from_str(&json(&view(&fs, &ran, &waived, false))).unwrap();
        assert!(plain.get("changed").is_none() && plain.get("hotspots").is_none());
        let skipped = vec!["cycles".to_owned()];
        let hot = [Hotspot { file: "a.js".to_owned(), commits: 2, lines: 5, test: false, findings: Vec::new() }];
        let mut v = view(&fs, &ran, &waived, false);
        v.mark = Mark::Commit { commit: "abc", reference: "main" };
        v.changed = Some(Changed { against: "abc", files: 1, skipped: &skipped });
        v.hotspots = Some(&hot);
        let got: serde_json::Value = serde_json::from_str(&json(&v)).unwrap();
        assert_eq!(got["mark"], serde_json::json!({ "kind": "commit", "commit": "abc", "ref": "main" }));
        assert_eq!(got["changed"], serde_json::json!({ "against": "abc", "files": 1, "skipped": ["cycles"] }));
        assert_eq!(
            got["hotspots"],
            serde_json::json!([{ "file": "a.js", "commits": 2, "lines": 5, "test": false, "findings": [] }])
        );
        assert!(got["summary"].as_str().unwrap().contains("above the mark at abc (main)"));
        assert!(got.get("testFollowsCode").is_none() && got.get("hotspotsWindow").is_none());
        v.hotspots_window = Some(HotWindow { since: "30d", from: "2026-11-13T09:00:00Z" });
        let got: serde_json::Value = serde_json::from_str(&json(&v)).unwrap();
        assert_eq!(got["hotspotsWindow"], serde_json::json!({ "since": "30d", "from": "2026-11-13T09:00:00Z" }));
        let follows = [Follows { test: "a.test.js".to_owned(), subject: "a.js".to_owned(), commits: 3, followed: 3 }];
        v.follows = Some(&follows);
        let got: serde_json::Value = serde_json::from_str(&json(&v)).unwrap();
        assert_eq!(
            got["testFollowsCode"],
            serde_json::json!([{ "test": "a.test.js", "subject": "a.js", "commits": 3, "followed": 3 }])
        );
    }

    #[test]
    fn the_inventory_lists_each_file_read_only_when_given() {
        use crate::checks::context::SourceFile;
        use crate::checks::finding::Scope;
        let (ran, waived) = (vec!["size".to_owned()], BTreeMap::new());
        let pack = crate::lang::pack_of("a.py").unwrap();
        let text = "# c\nA = 1\n\nB = 2\n".to_owned();
        let files = [SourceFile::new("a.py".into(), "a.py".to_owned(), pack, false, Scope::Runtime, text)];
        let mut v = view(&[], &ran, &waived, false);
        let plain: serde_json::Value = serde_json::from_str(&json(&v)).unwrap();
        assert!(plain.get("inventory").is_none());
        v.inventory = Some(&files);
        let got: serde_json::Value = serde_json::from_str(&json(&v)).unwrap();
        assert_eq!(
            got["inventory"],
            serde_json::json!([{ "path": "a.py", "language": pack.id, "test": false, "codeLines": 2 }])
        );
    }

    #[test]
    fn a_whole_rate_is_an_integer() {
        assert_eq!(rate(0.0).to_string(), "0");
        assert_eq!(rate(1.0).to_string(), "1");
        assert_eq!(rate(0.125).to_string(), "0.125");
    }

    #[test]
    fn lists_the_entries_that_fell_from_what_to_what() {
        let (ran, waived) = (vec!["size".to_owned()], BTreeMap::new());
        let fell = [
            Fell { key: "c|r|a.ts|k".to_owned(), was: Entry::flat(2, None), now: Entry::flat(1, None) },
            Fell { key: "size|file|b.py|file".to_owned(), was: Entry::flat(1, Some(500)), now: Entry::flat(0, None) },
            Fell {
                key: "size|function|b.py|run".to_owned(),
                was: Entry::of_measures(vec![410, 170]),
                now: Entry::of_measures(vec![410, 120]),
            },
        ];
        let mut v = view(&[], &ran, &waived, false);
        v.shrunk = &fell;
        let out: serde_json::Value = serde_json::from_str(&json(&v)).unwrap();
        assert_eq!(out["baselineFell"], 3);
        assert_eq!(
            out["baselineFellEntries"],
            serde_json::json!([
                { "key": "c|r|a.ts|k", "was": { "n": 2 }, "now": { "n": 1 } },
                { "key": "size|file|b.py|file", "was": { "n": 1, "m": 500 }, "now": { "n": 0 } },
                { "key": "size|function|b.py|run", "was": { "n": 2, "m": 410, "ms": [410, 170] },
                  "now": { "n": 2, "m": 410, "ms": [410, 120] } },
            ])
        );
        v.shrunk = &[];
        let out: serde_json::Value = serde_json::from_str(&json(&v)).unwrap();
        assert_eq!(
            (out["baselineFell"].clone(), out["baselineFellEntries"].clone()),
            (0.into(), serde_json::json!([]))
        );
    }
}
