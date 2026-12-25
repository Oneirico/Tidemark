//! Markdown for a CI job's step summary (#35): what is new, the counts, and
//! what fell — readable on the run's page without code scanning.
use super::coupling::coupling_markdown;
use super::escape::escape;
use super::renamed::{cure, listed};
use super::{View, against, counts, plural, sorted, total_waived};
use crate::checks::finding::Finding;

// A step summary is read, not searched: past this many rows the rest is a count.
const MAX_ROWS: usize = 50;

fn row(f: &Finding) -> String {
    let place = if f.line > 0 { format!("{}:{}", f.file, f.line) } else { f.file.clone() };
    format!("| {}/{} | {} | {} |", escape(&f.check), escape(&f.rule), escape(&place), escape(&f.message))
}

fn table(fresh: &[&Finding]) -> Vec<String> {
    let mut lines = vec!["| Check | File | What to do |".to_owned(), "|---|---|---|".to_owned()];
    lines.extend(fresh.iter().take(MAX_ROWS).map(|f| row(f)));
    if fresh.len() > MAX_ROWS {
        lines.push(format!("\n…and {} more: run `tidemark report` for all of them.", fresh.len() - MAX_ROWS));
    }
    lines
}

fn tally(view: &View, fresh: usize) -> String {
    let c = counts(view.findings);
    format!(
        "{} file{} · {} finding{} (high {}, medium {}, low {}) · {fresh} above the mark · {} waived",
        view.files,
        plural(view.files),
        view.findings.len(),
        plural(view.findings.len()),
        c.high,
        c.medium,
        c.low,
        total_waived(view.waived)
    )
}

fn fell(view: &View) -> Vec<String> {
    if view.shrunk.is_empty() {
        return Vec::new();
    }
    let n = view.shrunk.len();
    let entries = if n == 1 { "entry" } else { "entries" };
    let head = if view.stale() {
        format!(
            "**FAIL (strict): {n} baseline {entries} fell but the mark was not lowered** — run `tidemark baseline` \
             and commit `.tidemark/baseline.json`:"
        )
    } else {
        format!("**{n} baseline {entries} fell** — run `tidemark baseline` to lower the mark:")
    };
    let mut lines = vec![String::new(), head, String::new()];
    lines.extend(view.shrunk.iter().take(MAX_ROWS).map(|f| format!("- {}", escape(&f.key))));
    if n > MAX_ROWS {
        lines.push(format!("- …and {} more", n - MAX_ROWS));
    }
    lines
}

/// The renames whose debt the baseline still holds under the old path (#176).
fn renamed(view: &View) -> Vec<String> {
    let Some(renamed) = view.renamed.filter(|r| !r.pending.is_empty()) else { return Vec::new() };
    let mut lines =
        vec![String::new(), "**Renamed**, and the baseline still holds the debt under the old path:".to_owned()];
    lines.push(String::new());
    lines.extend(listed(&renamed.pending, escape).into_iter().map(|l| format!("- {l}")));
    lines.extend([String::new(), cure(renamed, view.fresh().len())]);
    lines
}

pub fn markdown(view: &View) -> String {
    let fresh = sorted(view.fresh());
    let mark = escape(&against(view.mark));
    let mut lines = Vec::new();
    if fresh.is_empty() && view.stale() {
        lines.push(format!("### Tidemark: FAIL — nothing above {mark}, but the mark was not lowered"));
        lines.push(String::new());
        lines.push(tally(view, 0));
    } else if fresh.is_empty() {
        lines.push(format!("**Tidemark:** clean — nothing above {mark}. {}", tally(view, 0)));
    } else {
        let n = fresh.len();
        let verdict = if view.gating { "FAIL — " } else { "" };
        lines.push(format!("### Tidemark: {verdict}{n} new finding{} above {mark}", plural(n)));
        lines.push(String::new());
        lines.extend(table(&fresh));
        lines.push(String::new());
        lines.push(tally(view, n));
        if view.gating {
            lines.push(String::new());
            lines.push("Fix each, or waive one with `tidemark: allow <check> <reason>` on its line.".to_owned());
        }
    }
    lines.extend(renamed(view));
    lines.extend(fell(view));
    if let Some((c, window)) = view.coupling.zip(view.hotspots_window) {
        lines.extend(coupling_markdown(c, window));
    }
    lines.join("\n") + "\n"
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::super::fixture::{finding, view};
    use super::*;
    use crate::checks::finding::Severity;
    use crate::engine::baseline::{Entry, Fell};

    fn fell_entry(key: &str) -> Fell {
        Fell { key: key.to_owned(), was: Entry { n: 2, m: None }, now: Entry { n: 1, m: None } }
    }

    #[test]
    fn new_findings_are_a_table_worst_first_with_the_counts() {
        let fs = [
            finding(Severity::Low, "b.js", 3, true),
            finding(Severity::High, "a.js", 2, true),
            finding(Severity::Medium, "c.js", 0, false),
        ];
        let (ran, waived) = (vec!["parse".to_owned()], BTreeMap::new());
        let md = markdown(&view(&fs, &ran, &waived, true));
        let lines: Vec<&str> = md.lines().collect();
        assert_eq!(lines[0], "### Tidemark: FAIL — 2 new findings above the baseline");
        assert_eq!(lines[2], "| Check | File | What to do |");
        assert_eq!(lines[4], "| parse/syntax | a.js:2 | does not parse |");
        assert_eq!(lines[5], "| parse/syntax | b.js:3 | does not parse |");
        assert!(!md.contains("c.js"), "an inherited finding is not news");
        assert!(md.contains("3 files · 3 findings (high 1, medium 1, low 1) · 2 above the mark · 0 waived"));
        assert!(md.contains("tidemark: allow <check> <reason>"));
    }

    #[test]
    fn a_report_does_not_say_fail() {
        let fs = [finding(Severity::High, "a.js", 2, true)];
        let (ran, waived) = (vec![], BTreeMap::new());
        let md = markdown(&view(&fs, &ran, &waived, false));
        assert!(md.starts_with("### Tidemark: 1 new finding above the baseline\n"), "{md}");
        assert!(!md.contains("FAIL") && !md.contains("allow"));
    }

    #[test]
    fn a_clean_run_is_one_line() {
        let fs = [finding(Severity::High, "a.js", 2, false)];
        let (ran, waived) = (vec![], BTreeMap::new());
        let md = markdown(&view(&fs, &ran, &waived, true));
        assert_eq!(
            md,
            "**Tidemark:** clean — nothing above the baseline. 3 files · 1 finding (high 1, medium 0, low 0) · 0 above the mark · 0 waived\n"
        );
    }

    #[test]
    fn the_entries_that_fell_are_listed_clean_or_not() {
        let shrunk = [fell_entry("size|lines|a.js|a.js"), fell_entry("parse|syntax|b_c.js|*")];
        let (ran, waived) = (vec![], BTreeMap::new());
        let mut v = view(&[], &ran, &waived, true);
        v.shrunk = &shrunk;
        let md = markdown(&v);
        assert!(md.starts_with("**Tidemark:** clean"));
        assert!(md.contains("\n**2 baseline entries fell** — run `tidemark baseline` to lower the mark:\n"));
        assert!(md.contains("\n- size\\|lines\\|a.js\\|a.js\n- parse\\|syntax\\|b\\_c.js\\|\\*\n"), "{md}");
    }

    #[test]
    fn a_message_with_a_pipe_a_backtick_or_a_tag_stays_in_its_cell() {
        let mut f = finding(Severity::High, "a|b.js", 1, true);
        f.message = "`x | y`\nis <script>alert(1)</script> & [link](javascript:0)".to_owned();
        let (fs, ran, waived) = ([f], vec![], BTreeMap::new());
        let md = markdown(&view(&fs, &ran, &waived, false));
        let row = md.lines().find(|l| l.starts_with("| parse/")).unwrap();
        assert_eq!(
            row,
            "| parse/syntax | a\\|b.js:1 | \\`x \\| y\\` is &lt;script&gt;alert(1)&lt;/script&gt; &amp; \\[link\\](javascript:0) |"
        );
        // Three cells: every `|` but the four borders is escaped.
        let bare = row.match_indices('|').filter(|(i, _)| !row[..*i].ends_with('\\')).count();
        assert_eq!(bare, 4);
    }

    #[test]
    fn plain_text_and_the_nearest_false_positive_pass_through() {
        assert_eq!(escape("src/a-b.js: 3 + 4 (ok)"), "src/a-b.js: 3 + 4 (ok)");
        assert_eq!(escape("a\\b"), "a\\\\b");
    }

    #[test]
    fn a_long_list_is_cut_with_a_count() {
        let fs: Vec<Finding> = (1..=MAX_ROWS as u32 + 2).map(|i| finding(Severity::Low, "a.js", i, true)).collect();
        let (ran, waived) = (vec![], BTreeMap::new());
        let md = markdown(&view(&fs, &ran, &waived, false));
        assert_eq!(md.lines().filter(|l| l.starts_with("| parse/")).count(), MAX_ROWS);
        assert!(md.contains("…and 2 more: run `tidemark report` for all of them."));
    }
}
