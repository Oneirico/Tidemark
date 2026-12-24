//! The text report, and the one-sentence summary the JSON carries.
use std::collections::BTreeMap;

use super::coupling::coupling_text;
use super::report_only::report_only_text;
use super::strict::stale_text;
use super::{
    Changed, Follows, HotWindow, Hotspot, Mark, Records, View, against, counts, plural, short, sorted, total_waived,
};
use crate::checks::finding::Finding;
use crate::engine::coverage::Shares;
use crate::engine::health::{Health, lowest};
use crate::engine::languages::unread;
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
        format!("\ntidemark: {} file{}, checks: {}", view.files, plural(view.files), checks.join(", ")),
        format!(
            "  {} finding{} (high {}, medium {}, low {}); {fresh} above the mark; {} waived",
            view.findings.len(),
            plural(view.findings.len()),
            c.high,
            c.medium,
            c.low,
            total_waived(view.waived)
        ),
    ];
    lines.extend(suspect_rules(view.findings, view.waived));
    lines.extend(report_only_text(view.report_only));
    let at_commit = matches!(view.mark, Mark::Commit { .. });
    if at_commit {
        lines.push(format!("  judged against {}, not the baseline file", against(view.mark)));
    }
    if !view.shrunk.is_empty() && at_commit {
        lines.push(format!(
            "  {} entries of that mark are gone or smaller — debt paid down since then",
            view.shrunk.len()
        ));
    } else if view.stale() {
        lines.extend(stale_text(view));
    } else if !view.shrunk.is_empty() {
        lines
            .push(format!("  {} baseline entries fell — run `tidemark baseline` to lower the mark", view.shrunk.len()));
    }
    if view.gating && fresh > 0 {
        lines.push(format!(
            "  FAIL: {fresh} new finding{}. Fix each, or waive one with `tidemark: allow <check> <reason>`; `tidemark explain <check>` says what a check wants.",
            plural(fresh)
        ));
    }
    lines
}

/// For an agent's edit hook (#52): one line per finding in the changed files,
/// worst first, each saying what to do — or one line when there is nothing.
fn changed_text(view: &View, changed: &Changed) -> String {
    let show = if view.gating { sorted(view.fresh()) } else { sorted(view.findings) };
    let n = changed.files;
    let scope = format!("{n} changed file{}, against {}", plural(n), against(view.mark));
    // The whole-repository checks are the full run's, and the agent should know they did not run.
    let rest = (!changed.skipped.is_empty()).then(|| format!("{} run in the full check", changed.skipped.join(", ")));
    if show.is_empty() {
        let tail = rest.map(|r| format!("; {r}")).unwrap_or_default();
        return format!("tidemark: clean — {scope}{tail}\n");
    }
    let mut lines = vec![format!("tidemark: {} to fix in {scope}:", show.len())];
    for f in show {
        let place = if f.line > 0 { format!("{}:{}", f.file, f.line) } else { f.file.clone() };
        lines.push(format!("  {place}  {}  [{}/{}]", f.message, f.check, f.rule));
    }
    if view.gating {
        lines.push(
            "Fix these before going on; a deliberate exception takes `tidemark: allow <check> <reason>` on the line. `tidemark explain <check>` says what a check wants."
                .to_owned(),
        );
    }
    if let Some(r) = rest {
        lines.push(format!("({r})"));
    }
    lines.join("\n") + "\n"
}

fn hotspot_text(hotspots: &[Hotspot], mark: Mark, window: Option<HotWindow>) -> Vec<String> {
    let since = match (window, mark) {
        (Some(w), _) => format!("in {} (since {})", w.since, w.from),
        (None, Mark::Commit { commit, reference }) => format!("since {} ({reference})", short(commit)),
        (None, Mark::Baseline) => return Vec::new(),
    };
    if hotspots.is_empty() {
        return Vec::new();
    }
    let mut lines = vec![format!("\nhotspots {since} — the files changed in most commits; report only")];
    for h in hotspots {
        let smells: Vec<String> = h
            .findings
            .iter()
            .map(|f| {
                let measure = f.measure.map(|m| format!(" {m}")).unwrap_or_default();
                format!("{}/{} {}{measure}", f.check, f.rule, f.key)
            })
            .collect();
        let test = if h.test { " (test)" } else { "" };
        let smells = if smells.is_empty() { String::new() } else { format!("  — {}", smells.join(", ")) };
        lines.push(format!("  {:>3} commits  {:>5} lines  {}{test}{smells}", h.commits, h.lines, h.file));
    }
    lines
}

fn follows_text(follows: &[Follows], mark: Mark) -> Vec<String> {
    let Mark::Commit { commit, reference } = mark else { return Vec::new() };
    if follows.is_empty() {
        return Vec::new();
    }
    let mut lines = vec![format!(
        "\ntests that follow the code since {} ({reference}) — assertion literals rewritten with nearly every change to what they test; report only",
        short(commit)
    )];
    for f in follows {
        let of = format!("{}/{}", f.followed, f.commits);
        lines.push(format!("  {of:>7} commits  {}  follows {}", f.test, f.subject));
    }
    lines
}

fn records_text(records: &Records, mark: Mark) -> Vec<String> {
    let Mark::Commit { commit, reference } = mark else { return Vec::new() };
    let mut lines = Vec::new();
    if !records.proposed.is_empty() {
        lines.push(
            "\ndecision records still Proposed — under review, or decided and never marked; report only".to_owned(),
        );
        lines.extend(records.proposed.iter().map(|r| format!("  {:>5} days  {}", r.days, r.file)));
    }
    if !records.accepted_at_once.is_empty() {
        let head =
            format!("\ndecision records accepted in one commit since {} ({reference}); report only", short(commit));
        lines.push(head);
        for b in &records.accepted_at_once {
            lines.push(format!("  {}  {} records: {}", short(&b.commit), b.files.len(), b.files.join(", ")));
        }
    }
    lines
}

// The few least healthy functions, each with what costs it most (#59).
const LOWEST: usize = 5;

fn health_text(health: &Health) -> Vec<String> {
    let mut lines = vec![format!(
        "\nhealth ({}): mean {} over {} functions; report only",
        health.model, health.mean, health.functions
    )];
    for (file, f) in lowest(health, LOWEST).into_iter().filter(|(_, f)| f.score < 10.0) {
        let why: Vec<String> =
            f.deductions.iter().map(|d| format!("{} {}/{} −{}", d.rule, d.measure, d.limit, d.points)).collect();
        lines.push(format!("  {:>4.1}  {file}:{} {}()  — {}", f.score, f.line, f.key, why.join(", ")));
    }
    lines
}

// A layer that says no line's test leaves padding unjudged there (#106):
// said in the gate as well, so a pass never hides it.
fn unmeasured_text(shares: &Shares) -> Vec<String> {
    let names: Vec<&str> = shares.layers.iter().filter(|l| !l.per_test).map(|l| l.name.as_str()).collect();
    if names.is_empty() {
        return Vec::new();
    }
    let names = names.join(", ");
    vec![format!(
        "
coverage/padded unmeasured in {names}: no per-test coverage (coverage.layers.<name>.tests)"
    )]
}

/// Once per run (#89): the checks that skipped a language the run read, so
/// no findings there is not taken for clean.
fn unread_text(view: &View) -> Vec<String> {
    let skipped = unread(view.ran, view.inventory.unwrap_or_default());
    if skipped.is_empty() {
        return Vec::new();
    }
    let mut lines =
        vec!["\nnot read (the language's pack lacks what the check needs; docs/checks.md#languages)".to_owned()];
    lines.extend(skipped.into_iter().map(|(check, packs)| format!("  {check}: {}", packs.join(", "))));
    lines
}

/// Findings grouped by check, worst first; `check` shows only those above the mark.
pub fn text(view: &View) -> String {
    if let Some(changed) = &view.changed {
        return changed_text(view, changed);
    }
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
    if !view.gating {
        lines.extend(hotspot_text(view.hotspots.unwrap_or_default(), view.mark, view.hotspots_window));
        let coupled = view.coupling.zip(view.hotspots_window);
        lines.extend(coupled.map(|(c, window)| coupling_text(c, window)).unwrap_or_default());
        lines.extend(follows_text(view.follows.unwrap_or_default(), view.mark));
        lines.extend(view.records.map(|r| records_text(r, view.mark)).unwrap_or_default());
        lines.extend(view.health.map(health_text).unwrap_or_default());
        lines.extend(unread_text(view));
    }
    lines.extend(view.coverage.map(unmeasured_text).unwrap_or_default());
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
    let mark = against(view.mark);
    if fresh.is_empty() {
        return format!("Nothing above {mark} ({all} finding{}, all already there).", plural(all));
    }
    let parts: Vec<String> = sorted(fresh.iter().copied())
        .iter()
        .map(|f| format!("{}/{} {} in {}", f.check, f.rule, f.key, f.file))
        .collect();
    let mut text = format!("{} finding{} above {mark}: ", fresh.len(), plural(fresh.len()));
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
    use super::super::HotFinding;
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
        assert!(out.contains("FAIL: 1 new finding. Fix each"));
    }

    #[test]
    fn says_when_the_baseline_fell_and_when_a_rule_is_suspect() {
        let fs = [finding(Severity::Low, "a.js", 1, false)];
        let (ran, waived) = (ran(), BTreeMap::from([("parse/syntax".to_owned(), 5)]));
        let mut v = view(&fs, &ran, &waived, false);
        let fell = [fallen("a"), fallen("b")];
        v.shrunk = &fell;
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

    const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

    #[test]
    fn changed_text_is_one_line_per_finding_or_one_line_when_clean() {
        let (ran, waived) = (ran(), BTreeMap::new());
        let skipped = vec!["cycles".to_owned(), "tag-dispatch".to_owned()];
        let fs = [finding(Severity::High, "a.js", 3, true), finding(Severity::Low, "old.js", 1, false)];
        let mut v = view(&fs, &ran, &waived, true);
        v.changed = Some(Changed { against: COMMIT, files: 1, skipped: &skipped });
        let want = "tidemark: 1 to fix in 1 changed file, against the baseline:\n  a.js:3  does not parse  [parse/syntax]\nFix these before going on; a deliberate exception takes `tidemark: allow <check> <reason>` on the line. `tidemark explain <check>` says what a check wants.\n(cycles, tag-dispatch run in the full check)\n";
        assert_eq!(text(&v), want);
        let old = [finding(Severity::Low, "old.js", 1, false)];
        let mut v = view(&old, &ran, &waived, true);
        v.changed = Some(Changed { against: COMMIT, files: 2, skipped: &[] });
        assert_eq!(text(&v), "tidemark: clean — 2 changed files, against the baseline\n");
    }

    #[test]
    fn a_run_judged_at_a_commit_says_so_and_lists_its_hotspots_in_the_report_only() {
        let (ran, waived) = (ran(), BTreeMap::new());
        let fs = [finding(Severity::High, "a.js", 3, true)];
        let hot = [Hotspot {
            file: "a.js".to_owned(),
            commits: 3,
            lines: 8,
            test: false,
            findings: vec![HotFinding {
                check: "size".to_owned(),
                rule: "file".to_owned(),
                key: "file".to_owned(),
                measure: Some(8),
                message: "m".to_owned(),
            }],
        }];
        let mut v = view(&fs, &ran, &waived, false);
        v.mark = Mark::Commit { commit: COMMIT, reference: "main" };
        v.hotspots = Some(&hot);
        let fell = [fallen("a")];
        v.shrunk = &fell;
        let out = text(&v);
        assert!(out.contains("\nhotspots since 0123456789 (main) — the files changed in most commits; report only\n    3 commits      8 lines  a.js  — size/file file 8\n"), "{out}");
        assert!(out.contains("  judged against the mark at 0123456789 (main), not the baseline file\n"), "{out}");
        assert!(out.contains("  1 entries of that mark are gone or smaller"), "{out}");
        assert!(summary(&v).starts_with("1 finding above the mark at 0123456789 (main): "));
        // `--since` (#72) names its window, with or without a commit to judge by.
        v.hotspots_window = Some(HotWindow { since: "30d", from: "2026-11-13T09:00:00Z" });
        for mark in [v.mark, Mark::Baseline] {
            v.mark = mark;
            let out = text(&v);
            assert!(
                out.contains("\nhotspots in 30d (since 2026-11-13T09:00:00Z) — the files changed in most"),
                "{out}"
            );
        }
        v.gating = true;
        assert!(!text(&v).contains("hotspots"), "the gate shows only what fails it");
    }

    #[test]
    fn tests_that_follow_the_code_are_listed_in_the_report_at_a_commit_and_never_in_the_gate() {
        let (ran, waived) = (ran(), BTreeMap::new());
        let follows = [Follows { test: "a.test.js".to_owned(), subject: "a.js".to_owned(), commits: 4, followed: 4 }];
        let mut v = view(&[], &ran, &waived, false);
        v.follows = Some(&follows);
        assert!(!text(&v).contains("follow the code"), "without a commit there is no history to speak of");
        v.mark = Mark::Commit { commit: COMMIT, reference: "main" };
        let out = text(&v);
        assert!(out.starts_with("tests that follow the code since 0123456789 (main) — "), "{out}");
        assert!(out.contains("\n      4/4 commits  a.test.js  follows a.js\n"), "{out}");
        v.gating = true;
        assert!(!text(&v).contains("follow the code"), "a report, never a gate");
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

    #[test]
    fn decision_records_git_reports_are_shown_by_report_against_a_commit_only() {
        let records = Records {
            proposed: vec![super::super::StaleRecord { file: "docs/adr/a.md".to_owned(), days: 69 }],
            accepted_at_once: vec![super::super::Batch {
                commit: "f".repeat(40),
                files: vec!["b.md".to_owned(), "c.md".to_owned()],
            }],
        };
        let mark = Mark::Commit { commit: "0123456789abcdef", reference: "main" };
        let got = records_text(&records, mark).join("\n");
        assert!(got.contains("\n     69 days  docs/adr/a.md"), "{got}");
        assert!(got.contains("since 0123456789 (main); report only\n  ffffffffff  2 records: b.md, c.md"), "{got}");
        assert!(records_text(&records, Mark::Baseline).is_empty());
        assert!(records_text(&Records::default(), mark).is_empty());
    }

    fn fallen(key: &str) -> crate::engine::baseline::Fell {
        use crate::engine::baseline::{Entry, Fell};
        Fell { key: key.to_owned(), was: Entry { n: 1, m: None }, now: Entry { n: 0, m: None } }
    }
}
