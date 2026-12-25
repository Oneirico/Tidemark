//! How a run is shown: text for a person, JSON for a scorecard, Markdown for
//! a CI step summary, SARIF 2.1.0 for code scanning (findings land inline on
//! the pull request).
use std::cmp::Ordering;
use std::collections::BTreeMap;

use serde::Serialize;

use crate::checks::context::SourceFile;
use crate::checks::finding::{Finding, Severity};
use crate::engine::baseline::Fell;
use crate::engine::config::ReportOnlyCheck;
use crate::engine::coverage::Shares;
use crate::engine::health::Health;

mod coupling;
mod escape;
mod explain;
mod impact;
mod json;
mod markdown;
mod overview;
mod overview_html;
mod renamed;
mod report_only;
mod sarif;
mod strict;
mod text;
mod unread;

pub use coupling::{Coupled, Coupling, Pair};
pub use explain::explained_text;
pub use impact::{ImpactBase, impact_json};
pub use json::json;
pub use markdown::markdown;
pub use overview::{overview_json, overview_text};
pub use overview_html::overview_html;
#[cfg(test)]
pub(crate) use overview_html::tests as overview_html_tests;
pub use renamed::Renamed;
pub use sarif::sarif;
pub use text::{summary, text};

/// Everything a format needs. `findings` carry their baseline state.
pub struct View<'a> {
    /// The root's path inside its repository, `.` at its top (#194).
    pub root: &'a str,
    /// `HEAD` of the repository read, when there is one (#194).
    pub commit: Option<&'a str>,
    pub version: &'a str,
    pub files: usize,
    pub findings: &'a [Finding],
    pub ran: &'a [String],
    pub waived: &'a BTreeMap<String, u32>,
    /// Baseline entries that fell.
    pub shrunk: &'a [Fell],
    /// `check`: show only what is above the mark, and say FAIL.
    pub gating: bool,
    /// `--strict` / `baseline.strict` (#87): an entry that fell fails `check`
    /// until `tidemark baseline` lowers the committed mark.
    pub strict: bool,
    /// What the run was judged against.
    pub mark: Mark<'a>,
    /// `--changed`: the short answer for an agent's edit hook (#52).
    pub changed: Option<Changed<'a>>,
    /// `--base`: the files changed in most commits since then (#53).
    pub hotspots: Option<&'a [Hotspot]>,
    /// `--since` (#72): the hotspots were counted over this window, not since `--base`.
    pub hotspots_window: Option<HotWindow<'a>>,
    /// `--since`: the files that keep changing in the same commits (#147).
    pub coupling: Option<&'a Coupling>,
    /// `--base`: the tests rewritten with their subject's every change (#94).
    pub follows: Option<&'a [Follows]>,
    /// `--base`: decision records git says have drifted (#87).
    pub records: Option<&'a Records>,
    /// Every function's score (#59), when `complexity` ran: report only.
    pub health: Option<&'a Health>,
    /// `--coverage` (#92): per module, the share of lines each test layer ran.
    pub coverage: Option<&'a Shares>,
    /// The files the run read (#70), listed with their code lines in the JSON;
    /// `None` where the run reads a few (`--changed`, MCP).
    pub inventory: Option<&'a [SourceFile]>,
    /// The checks in report-only mode, and those whose end date passed (#91).
    pub report_only: &'a [ReportOnlyCheck],
    /// The renames behind some of the new findings (#176).
    pub renamed: Option<&'a Renamed>,
}

impl View<'_> {
    /// What is above the mark.
    fn fresh(&self) -> Vec<&Finding> {
        self.findings.iter().filter(|f| f.is_new()).collect()
    }

    /// Strict mode, and the baseline file still holds entries this run found
    /// lower: the slack a fix left is open until the mark is lowered (#87). A
    /// mark at a commit (`--base`) is not the file, and lowering it is no fix.
    pub fn stale(&self) -> bool {
        self.strict && self.gating && self.mark == Mark::Baseline && !self.shrunk.is_empty()
    }

    /// The exit code `check` gives this run: 1 above the mark, or stale.
    pub fn failed(&self) -> bool {
        self.gating && (self.findings.iter().any(Finding::is_new) || self.stale())
    }
}

/// The committed baseline file, or (`--base`, #51) the mark at a commit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark<'a> {
    Baseline,
    Commit {
        /// The full id.
        commit: &'a str,
        /// What the person named it.
        reference: &'a str,
    },
}

/// What `--changed` judged.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Changed<'a> {
    /// The commit the files differ from.
    pub against: &'a str,
    /// How many of the run's files changed.
    pub files: usize,
    /// The enabled checks that need every file, left to the full run.
    pub skipped: &'a [String],
}

/// The window `--since` counted the hotspots over (#72).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct HotWindow<'a> {
    /// As the person wrote it: `30d`, `12w`, a date.
    pub since: &'a str,
    /// Its first second, `YYYY-MM-DDThh:mm:ssZ`; it ends at HEAD's commit.
    pub from: &'a str,
}

/// A file a feature keeps changing, with what the size and complexity checks found in it.
#[derive(Clone, Debug, Serialize)]
pub struct Hotspot {
    pub file: String,
    pub commits: u32,
    /// Lines that hold code, comments blanked: what `size` counts.
    pub lines: u64,
    pub test: bool,
    pub findings: Vec<HotFinding>,
}

/// A test file whose assertion literals changed in nearly every commit that
/// changed its subject (#94): it follows the code instead of constraining it.
#[derive(Clone, Debug, Serialize)]
pub struct Follows {
    pub test: String,
    pub subject: String,
    /// The subject's commits since the base.
    pub commits: u32,
    /// Those that also rewrote the test's assertion literals.
    pub followed: u32,
}

/// What git says of the decision records (#87): report only, never gating.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Records {
    /// Proposed for longer than `proposedDays`, oldest first.
    pub proposed: Vec<StaleRecord>,
    /// Commits since the base that accepted `acceptedAtOnce` or more records.
    pub accepted_at_once: Vec<Batch>,
}

impl Records {
    pub fn is_empty(&self) -> bool {
        self.proposed.is_empty() && self.accepted_at_once.is_empty()
    }
}

/// A record Proposed since its first commit, `days` before the run's commit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct StaleRecord {
    pub file: String,
    pub days: u64,
}

/// One commit that moved many records to Accepted: a blanket approval, not
/// a decision each.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Batch {
    pub commit: String,
    pub files: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct HotFinding {
    pub check: String,
    pub rule: String,
    pub key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub measure: Option<u64>,
    pub message: String,
}

/// An id as a person reads it.
fn short(id: &str) -> &str {
    id.get(..10).unwrap_or(id)
}

/// What the run was judged against, in a sentence.
fn against(mark: Mark) -> String {
    match mark {
        Mark::Baseline => "the baseline".to_owned(),
        Mark::Commit { commit, reference } => format!("the mark at {} ({reference})", short(commit)),
    }
}

/// Worst first, then by file and line.
fn order(a: &Finding, b: &Finding) -> Ordering {
    a.severity.cmp(&b.severity).then_with(|| a.file.cmp(&b.file)).then_with(|| a.line.cmp(&b.line))
}

fn sorted<'a>(findings: impl IntoIterator<Item = &'a Finding>) -> Vec<&'a Finding> {
    let mut v: Vec<&Finding> = findings.into_iter().collect();
    v.sort_by(|a, b| order(a, b));
    v
}

/// Findings per severity: high, medium, low.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Counts {
    high: usize,
    medium: usize,
    low: usize,
}

fn counts<'a>(findings: impl IntoIterator<Item = &'a Finding>) -> Counts {
    let mut c = Counts::default();
    for f in findings {
        match f.severity {
            Severity::High => c.high += 1,
            Severity::Medium => c.medium += 1,
            Severity::Low => c.low += 1,
        }
    }
    c
}

fn total_waived(waived: &BTreeMap<String, u32>) -> u64 {
    waived.values().map(|n| u64::from(*n)).sum()
}

/// The plural ending of a count: "1 finding", "2 findings".
pub fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

#[cfg(test)]
mod tests_threads;

#[cfg(test)]
pub(crate) mod fixture {
    use super::*;
    use crate::checks::finding::BaselineState;

    pub fn finding(sev: Severity, file: &str, line: u32, new: bool) -> Finding {
        let mut f = Finding::new("parse", "syntax", sev, file, line, file, "does not parse");
        f.baseline = Some(if new { BaselineState::New } else { BaselineState::Unchanged });
        f
    }

    pub fn view<'a>(
        findings: &'a [Finding],
        ran: &'a [String],
        waived: &'a BTreeMap<String, u32>,
        gating: bool,
    ) -> View<'a> {
        View {
            root: ".",
            commit: None,
            version: "0.5.0",
            files: 3,
            findings,
            ran,
            waived,
            shrunk: &[],
            gating,
            strict: false,
            mark: Mark::Baseline,
            changed: None,
            hotspots: None,
            hotspots_window: None,
            coupling: None,
            follows: None,
            records: None,
            health: None,
            coverage: None,
            inventory: None,
            report_only: &[],
            renamed: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fixture::finding;
    use super::*;

    #[test]
    fn sorts_by_severity_then_file_then_line() {
        let fs = [
            finding(Severity::Low, "a.js", 1, false),
            finding(Severity::High, "b.js", 9, false),
            finding(Severity::High, "b.js", 2, false),
            finding(Severity::High, "a.js", 5, false),
        ];
        let got: Vec<(&str, u32)> = sorted(&fs).iter().map(|f| (f.file.as_str(), f.line)).collect();
        assert_eq!(got, [("a.js", 5), ("b.js", 2), ("b.js", 9), ("a.js", 1)]);
    }
}
