//! The text report, and the one-sentence summary the JSON carries.
use std::collections::BTreeMap;

use super::{MARK, View, counts, plural, sorted, total_waived};
use crate::checks::finding::Finding;
use crate::engine::run::waiver_rates;

// A rule needs a few waivers before its rate says anything.
const SUSPECT_RATE: f64 = 0.1;
const SUSPECT_MIN_WAIVED: u32 = 5;

fn suspect_rules(findings: &[Finding], waived: &BTreeMap<String, u32>) -> Vec<String> {
    waiver_rates(findings, waived)
        .into_iter()
        .filter(|(_, r)| r.waived >= SUSPECT_MIN_WAIVED && r.waiver_rate > SUSPECT_RATE)
        .map(|(id, r)| {
            format!(
                "  {id}: {} % waived ({} of {}) — this rule may be wrong; open an issue on Tidemark",
                (r.waiver_rate * 100.0).round(),
                r.waived,
                r.waived + r.findings
            )
        })
        .collect()
}

/// The run in a few lines: what was read, how many, what the mark is, and whether it failed.
fn footer(view: &View, fresh: usize) -> Vec<String> {
    let c = counts(view.findings);
    let checks: Vec<&str> = view.ran.iter().map(String::as_str).filter(|id| *id != "waivers").collect();
    let mut lines = vec![
        format!("\ntidemark: {} files, checks: {}", view.files, checks.join(", ")),
        format!(
            "  {} findings (high {}, medium {}, low {}); {fresh} above the mark; {} waived",
            view.findings.len(),
            c.high,
            c.medium,
            c.low,
            total_waived(view.waived)
        ),
    ];
    lines.extend(suspect_rules(view.findings, view.waived));
    if view.shrunk > 0 {
        lines.push(format!("  {} baseline entries fell — run `tidemark baseline` to lower the mark", view.shrunk));
    }
    if view.gating && fresh > 0 {
        lines.push(format!(
            "  FAIL: {fresh} new finding(s). Fix them, or waive one with `tidemark: allow <check> <reason>`."
        ));
    }
    lines
}

/// Findings grouped by check, worst first; `check` shows only those above the mark.
pub fn text(view: &View) -> String {
    let fresh = view.fresh();
    let show = if view.gating { sorted(fresh.iter().copied()) } else { sorted(view.findings) };
    let mut lines: Vec<String> = Vec::new();
    // Grouped in the order each check first appears among the sorted findings.
    let mut groups: Vec<(&str, Vec<&Finding>)> = Vec::new();
    for f in show {
        match groups.iter_mut().find(|(c, _)| *c == f.check) {
            Some((_, fs)) => fs.push(f),
            None => groups.push((&f.check, vec![f])),
        }
    }
    for (check, fs) in groups {
        lines.push(format!("\n{check}"));
        for f in fs {
            let place = if f.line > 0 { format!("{}:{}", f.file, f.line) } else { f.file.clone() };
            let tag = if !view.gating && f.is_new() { "  [new]" } else { "" };
            lines.push(format!("  {:<6} {:<18} {place}  {}{tag}", f.severity.as_str(), f.rule, f.message));
        }
    }
    lines.extend(footer(view, fresh.len()));
    let body = lines.join("\n");
    format!("{}\n", body.strip_prefix('\n').unwrap_or(&body))
}

// One sentence for a person or a portal (an evidence `summary`, at most 500
// characters): how many are above the mark, and the worst by name.
const SUMMARY_MAX: usize = 500;

fn truncate(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

pub fn summary(view: &View) -> String {
    let fresh = view.fresh();
    let all = view.findings.len();
    if fresh.is_empty() {
        return format!("Nothing above {MARK} ({all} finding{}, all already there).", plural(all));
    }
    let parts: Vec<String> = sorted(fresh.iter().copied())
        .iter()
        .map(|f| format!("{}/{} {} in {}", f.check, f.rule, f.key, f.file))
        .collect();
    let mut text = format!("{} finding{} above {MARK}: ", fresh.len(), plural(fresh.len()));
    for (i, p) in parts.iter().enumerate() {
        let more = parts.len() - i - 1;
        let sep = if i > 0 { "; " } else { "" };
        let tail = if more > 0 { format!("; and {more} more.") } else { ".".to_owned() };
        if text.chars().count() + sep.len() + p.chars().count() + tail.chars().count() > SUMMARY_MAX {
            return truncate(&format!("{text}{sep}and {} more.", parts.len() - i), SUMMARY_MAX);
        }
        text.push_str(sep);
        text.push_str(p);
    }
    text + "."
}

#[cfg(test)]
mod tests {
    use super::super::fixture::{finding, view};
    use super::*;
    use crate::checks::finding::Severity;

    fn ran() -> Vec<String> {
        vec!["parse".to_owned(), "waivers".to_owned()]
    }

    #[test]
    fn report_lists_every_finding_and_tags_the_new() {
        let fs = [finding(Severity::Medium, "b.js", 0, false), finding(Severity::High, "a.js", 3, true)];
        let (ran, waived) = (ran(), BTreeMap::new());
        let out = text(&view(&fs, &ran, &waived, false));
        let want = "parse\n  high   syntax             a.js:3  does not parse  [new]\n  medium syntax             b.js  does not parse\n\ntidemark: 3 files, checks: parse\n  2 findings (high 1, medium 1, low 0); 1 above the mark; 0 waived\n";
        assert_eq!(out, want);
    }

    #[test]
    fn check_shows_only_what_is_new_and_fails() {
        let fs = [finding(Severity::Medium, "b.js", 0, false), finding(Severity::High, "a.js", 3, true)];
        let (ran, waived) = (ran(), BTreeMap::new());
        let out = text(&view(&fs, &ran, &waived, true));
        assert!(out.contains("a.js:3  does not parse\n"));
        assert!(!out.contains("b.js"));
        assert!(out.contains("FAIL: 1 new finding(s)."));
    }

    #[test]
    fn says_when_the_baseline_fell_and_when_a_rule_is_suspect() {
        let fs = [finding(Severity::Low, "a.js", 1, false)];
        let (ran, waived) = (ran(), BTreeMap::from([("parse/syntax".to_owned(), 5)]));
        let mut v = view(&fs, &ran, &waived, false);
        v.shrunk = 2;
        let out = text(&v);
        assert!(out.contains("  parse/syntax: 83 % waived (5 of 6) — this rule may be wrong"));
        assert!(out.contains("  2 baseline entries fell — run `tidemark baseline` to lower the mark"));
        assert!(out.contains("; 5 waived"));
    }

    #[test]
    fn summary_names_the_worst_or_says_nothing_is_new() {
        let (ran, waived) = (ran(), BTreeMap::new());
        let old = [finding(Severity::Low, "a.js", 1, false)];
        assert_eq!(
            summary(&view(&old, &ran, &waived, false)),
            "Nothing above the baseline (1 finding, all already there)."
        );
        let fs = [finding(Severity::Low, "b.js", 1, true), finding(Severity::High, "a.js", 1, true)];
        assert_eq!(
            summary(&view(&fs, &ran, &waived, false)),
            "2 findings above the baseline: parse/syntax a.js in a.js; parse/syntax b.js in b.js."
        );
    }

    #[test]
    fn summary_stops_at_500_characters() {
        let (ran, waived) = (ran(), BTreeMap::new());
        let fs: Vec<Finding> =
            (0..40).map(|i| finding(Severity::High, &format!("src/file{i:02}.js"), 1, true)).collect();
        let s = summary(&view(&fs, &ran, &waived, false));
        assert!(s.chars().count() <= 500);
        assert!(s.ends_with(" more."), "{s}");
    }
}
