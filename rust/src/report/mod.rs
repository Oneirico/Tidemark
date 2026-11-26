//! How a run is shown: text for a person, JSON for a scorecard, SARIF 2.1.0
//! for code scanning (findings land inline on the pull request).
use std::cmp::Ordering;
use std::collections::BTreeMap;

use crate::checks::finding::{Finding, Severity};

mod json;
mod sarif;
mod text;

pub use json::json;
pub use sarif::sarif;
pub use text::{summary, text};

/// Everything a format needs. `findings` carry their baseline state.
pub struct View<'a> {
    pub root: &'a str,
    pub version: &'a str,
    pub files: usize,
    pub findings: &'a [Finding],
    pub ran: &'a [String],
    pub waived: &'a BTreeMap<String, u32>,
    /// Baseline entries that fell.
    pub shrunk: usize,
    /// `check`: show only what is above the mark, and say FAIL.
    pub gating: bool,
}

impl View<'_> {
    /// What is above the mark.
    fn fresh(&self) -> Vec<&Finding> {
        self.findings.iter().filter(|f| f.is_new()).collect()
    }
}

/// What every format is judged against until `--base` is rebuilt.
const MARK: &str = "the baseline";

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

fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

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
        View { root: "/r", version: "0.5.0", files: 3, findings, ran, waived, shrunk: 0, gating }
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
