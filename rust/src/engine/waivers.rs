//! `tidemark: allow <check> <reason>` on the line, or alone on the line above,
//! waives that check there. The reason is required: a waiver nobody can read
//! later is an escape hatch, and counting those is half of what Tidemark is for.
//! `tidemark: allow <check> until <YYYY-MM-DD> <reason>` waives through that
//! day (#34): after it the finding returns, saying the waiver expired. "Today"
//! is the moment the CLI gives, HEAD's commit time: the engine reads no clock.
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Component, Path};
use std::sync::LazyLock;

use regex::Regex;

use crate::checks::context::{SourceFile, StyleFile};
use crate::checks::finding::{Finding, Severity};

pub struct Waived {
    pub kept: Vec<Finding>,
    /// `check/rule` → findings waived: the measure of whether a rule is wrong.
    pub waived: BTreeMap<String, u32>,
}

// The reason runs to the end of the line, less a comment's closer (`*/`,
// `-->`, Julia's `=#`). `\w` is spelt out: Rust's is Unicode, a check id is not.
static ALLOW: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"tidemark:\s*allow\s+([A-Za-z0-9_:-]+)(?:\s+(\S.*?))?\s*(?:\*/|-->|=#)?\s*$").ok());

const CLOSERS: [&str; 3] = ["*/", "-->", "=#"];

// Only `until` followed by something date-shaped is an expiry: "until the
// upstream fix lands" was a reason before #34 and still is.
static UNTIL: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^until\s+([0-9]{4}-[0-9]{2}-[0-9]{2})(?:\s+(\S.*))?$").ok());

const DAY: i64 = 86_400;

#[derive(Debug, PartialEq, Eq)]
enum Until {
    Always,
    /// The last day waived, in days since 1970-01-01.
    Day(i64, String),
    /// Date-shaped but no day of the calendar (`2027-02-30`): it waives
    /// nothing, rather than waive for ever by a typo.
    NotADate(String),
}

struct Waiver {
    check: String,
    reason: String,
    until: Until,
    /// 1-based: where the waiver is written.
    line: u32,
}

fn parse_waiver(text: &str, line: u32) -> Option<Waiver> {
    let caps = ALLOW.as_ref()?.captures(text)?;
    let check = caps.get(1)?.as_str().to_owned();
    let reason = caps.get(2).map_or("", |m| m.as_str());
    // The optional reason is tried first, so in `allow c -->` the closer alone
    // is taken for one: a bare waiver must not pass for a reasoned one.
    let reason = if CLOSERS.contains(&reason) { "" } else { reason };
    let (until, reason) = until_of(reason);
    Some(Waiver { check, reason: reason.to_owned(), until, line })
}

/// The expiry a reason starts with, and the reason after it.
fn until_of(reason: &str) -> (Until, &str) {
    let Some(caps) = UNTIL.as_ref().and_then(|re| re.captures(reason)) else { return (Until::Always, reason) };
    let (Some(date), rest) = (caps.get(1), caps.get(2).map_or("", |m| m.as_str())) else {
        return (Until::Always, reason);
    };
    let date = date.as_str().to_owned();
    match day_of(&date) {
        Some(day) => (Until::Day(day, date), rest),
        None => (Until::NotADate(date), rest),
    }
}

/// `YYYY-MM-DD` as days since 1970-01-01, if it is a day of the calendar.
pub(crate) fn day_of(date: &str) -> Option<i64> {
    let mut parts = date.split('-').map(str::parse::<i64>);
    let (Some(Ok(y)), Some(Ok(m)), Some(Ok(d)), None) = (parts.next(), parts.next(), parts.next(), parts.next()) else {
        return None;
    };
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let length = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return None,
    };
    if !(1..=length).contains(&d) {
        return None;
    }
    // Days from civil (H. Hinnant): years start in March, so February's
    // length is the last thing in a year.
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let year_of_era = y - era * 400;
    let day_of_year = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    Some(era * 146_097 + year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year - 719_468)
}

impl Waiver {
    /// Why the waiver no longer waives at `now` (seconds since the epoch), if
    /// it does not. Without a `now` (no commit to date the run by) a dated
    /// waiver still waives: nothing can say it expired.
    fn lapsed(&self, now: Option<i64>) -> Option<String> {
        match &self.until {
            Until::Always => None,
            Until::Day(day, date) => {
                now.filter(|now| now.div_euclid(DAY) > *day).map(|_| format!("the waiver expired: it ran until {date}"))
            }
            Until::NotADate(date) => Some(format!("the waiver waives nothing: {date} is not a date")),
        }
    }
}

/// The waiver covering 1-based `line`. `code` is the line's code with comments
/// blanked; None means none of the file is code (a file no pack reads).
fn waiver_at(raw: &[String], code: Option<&[String]>, line: u32) -> Option<Waiver> {
    let at = usize::try_from(line).ok()?.checked_sub(1)?;
    if let Some(w) = raw.get(at).and_then(|text| parse_waiver(text, line)) {
        return Some(w);
    }
    // The line above counts only when it holds nothing but the waiver: a waiver
    // trailing another line of code belongs to that line, not to the next one.
    let above = at.checked_sub(1)?;
    let blank = code.is_none_or(|code| code.get(above).is_none_or(|c| c.trim().is_empty()));
    if !blank {
        return None;
    }
    raw.get(above).and_then(|text| parse_waiver(text, line - 1))
}

/// A finding an imported tool reports in a file Tidemark does not read as
/// source (a lockfile, a YAML) can still be waived on its line: read the file
/// for that. Never outside the repository, whatever the tool said.
fn read_outside(root: &Path, rel: &str) -> Option<Vec<String>> {
    let path = Path::new(rel);
    if !path.components().all(|c| matches!(c, Component::Normal(_))) {
        return None;
    }
    let bytes = std::fs::read(root.join(path)).ok()?;
    Some(String::from_utf8_lossy(&bytes).split('\n').map(str::to_owned).collect())
}

/// Drop the findings a reasoned waiver covers; add a `waivers/no-reason`
/// finding for each waiver without a reason. `files` and `sheets` are the
/// run's; a finding in another file (an imported tool's, in a YAML) is read from `root`.
/// `now` dates the run, for waivers with an expiry.
pub fn apply_waivers(
    root: &Path,
    findings: Vec<Finding>,
    files: &[SourceFile],
    sheets: &[StyleFile],
    now: Option<i64>,
) -> Waived {
    let by_rel: HashMap<&str, &SourceFile> = files.iter().map(|f| (f.rel.as_str(), f)).collect();
    let styles: HashMap<&str, &StyleFile> = sheets.iter().map(|s| (s.rel.as_str(), s)).collect();
    let mut sheet_lines: HashMap<&str, (Vec<String>, Vec<String>)> = HashMap::new();
    let mut outside: HashMap<String, Option<Vec<String>>> = HashMap::new();
    let mut kept = Vec::new();
    let mut waived = BTreeMap::new();
    // Insertion order, deduplicated: several findings may share one bare waiver.
    let mut unreasoned: Vec<(String, u32)> = Vec::new();
    let mut seen = HashSet::new();
    for mut f in findings {
        // A finding about the whole file has no line to waive it on.
        let w = if f.line == 0 {
            None
        } else if let Some(sheet) = styles.get(f.file.as_str()) {
            // A component is source too: a waiver may be a comment of its scripts.
            let scripts = by_rel.get(f.file.as_str()).map(|sf| sf.parsed().comments.as_slice());
            let lines = || sheet.lines(scripts.unwrap_or_default());
            let (raw, code) = sheet_lines.entry(sheet.rel.as_str()).or_insert_with(lines);
            waiver_at(raw, Some(code), f.line)
        } else if let Some(sf) = by_rel.get(f.file.as_str()) {
            waiver_at(&sf.raw, Some(sf.code()), f.line)
        } else {
            let raw = outside.entry(f.file.clone()).or_insert_with(|| read_outside(root, &f.file));
            raw.as_deref().and_then(|raw| waiver_at(raw, None, f.line))
        };
        match w {
            // An expired waiver returns the finding as it was, key and all, so
            // it gates as new against a mark that never held it; only the
            // message says why.
            Some(w) if w.check == f.check && !w.reason.is_empty() => match w.lapsed(now) {
                None => {
                    *waived.entry(format!("{}/{}", f.check, f.rule)).or_insert(0) += 1;
                    continue;
                }
                Some(why) => f.message = format!("{} ({why})", f.message),
            },
            Some(w) if w.check == f.check && seen.insert((f.file.clone(), w.line)) => {
                unreasoned.push((f.file.clone(), w.line));
            }
            _ => {}
        }
        kept.push(f);
    }
    for (file, line) in unreasoned {
        kept.push(Finding::new(
            "waivers",
            "no-reason",
            Severity::Medium,
            &file,
            line,
            "allow-without-reason",
            "a `tidemark: allow` without a reason waives nothing — say why",
        ));
    }
    Waived { kept, waived }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checks::finding::Scope;
    use crate::lang::JAVASCRIPT;
    use std::path::PathBuf;

    fn source(rel: &str, lines: &[&str]) -> SourceFile {
        SourceFile::new(PathBuf::from(rel), rel.to_owned(), &JAVASCRIPT, false, Scope::Runtime, lines.join("\n"))
    }

    fn at(check: &str, file: &str, line: u32) -> Finding {
        Finding::new(check, "r", Severity::High, file, line, "k", "m")
    }

    fn ids(w: &Waived) -> Vec<String> {
        w.kept.iter().map(|f| format!("{}/{}@{}", f.check, f.rule, f.line)).collect()
    }

    fn nowhere() -> PathBuf {
        std::env::temp_dir().join(format!("tidemark-waivers-none-{}", std::process::id()))
    }

    #[test]
    fn a_reasoned_waiver_waives_its_check_a_bare_one_is_itself_a_finding() {
        let file =
            source("a.ts", &["const a = x; // tidemark: allow c local-only CLI", "const b = x; // tidemark: allow c"]);
        let w = apply_waivers(
            &nowhere(),
            vec![at("c", "a.ts", 1), at("c", "a.ts", 2), at("c", "a.ts", 2)],
            &[file],
            &[],
            None,
        );
        assert_eq!(w.waived, BTreeMap::from([("c/r".to_owned(), 1)]));
        assert_eq!(ids(&w), ["c/r@2", "c/r@2", "waivers/no-reason@2"]);
        let nr = w.kept.last().unwrap();
        assert_eq!(
            (nr.severity, nr.key.as_str(), nr.file.as_str()),
            (Severity::Medium, "allow-without-reason", "a.ts")
        );
    }

    #[test]
    fn a_waiver_for_another_check_waives_nothing_and_is_not_flagged() {
        let file = source(
            "a.ts",
            &["const a = x; // tidemark: allow other a reason", "const b = x; // tidemark: allow other"],
        );
        let w = apply_waivers(&nowhere(), vec![at("c", "a.ts", 1), at("c", "a.ts", 2)], &[file], &[], None);
        assert!(w.waived.is_empty());
        assert_eq!(ids(&w), ["c/r@1", "c/r@2"]);
    }

    #[test]
    fn a_waiver_alone_on_the_line_above_waives_the_next_line() {
        let file =
            source("a.ts", &["// tidemark: allow c a reason", "const a = x;", "// tidemark: allow c", "const b = x;"]);
        let w = apply_waivers(&nowhere(), vec![at("c", "a.ts", 2), at("c", "a.ts", 4)], &[file], &[], None);
        assert_eq!(w.waived.get("c/r"), Some(&1));
        assert_eq!(ids(&w), ["c/r@4", "waivers/no-reason@3"]);
    }

    #[test]
    fn a_waiver_trailing_a_line_of_code_does_not_cover_the_next_line() {
        let file = source("a.ts", &["const a = x; // tidemark: allow c a reason", "const b = x;"]);
        let w = apply_waivers(&nowhere(), vec![at("c", "a.ts", 2)], &[file], &[], None);
        assert!(w.waived.is_empty());
        assert_eq!(ids(&w), ["c/r@2"]);
    }

    #[test]
    fn a_finding_about_the_whole_file_is_never_waived() {
        let file = source("a.ts", &["// tidemark: allow c a reason"]);
        let w = apply_waivers(&nowhere(), vec![at("c", "a.ts", 0), at("c", "a.ts", 1)], &[file], &[], None);
        assert_eq!(ids(&w), ["c/r@0"]);
    }

    #[test]
    fn comment_closers_are_not_the_reason() {
        let w = |text: &str| parse_waiver(text, 1).map(|w| (w.check, w.reason));
        let pair = |c: &str, r: &str| Some((c.to_owned(), r.to_owned()));
        assert_eq!(w("/* tidemark: allow c a reason */"), pair("c", "a reason"));
        assert_eq!(w("<!-- tidemark: allow c -->"), pair("c", ""));
        assert_eq!(w("#= tidemark:allow sarif:gitleaks =#  "), pair("sarif:gitleaks", ""));
        assert_eq!(w("# tidemark: allow c  why it is fine  "), pair("c", "why it is fine"));
        assert_eq!(w("// tidemark: allowc reason"), None);
        assert_eq!(w("// tidemark: allow"), None);
        assert_eq!(w("x = 1 // tidemark: allow é reason"), None, "a check id is ASCII");
    }

    #[test]
    fn a_file_no_pack_reads_is_read_from_the_root_and_never_from_outside_it() {
        let root = std::env::temp_dir().join(format!("tidemark-waivers-{}", std::process::id()));
        std::fs::create_dir_all(root.join("ci")).unwrap();
        let yaml = "key: 1 # tidemark: allow sarif:x a test fixture\n# tidemark: allow sarif:x a reason\nkey: 2\n# tidemark: allow sarif:x\nkey: 3\n";
        std::fs::write(root.join("ci/a.yml"), yaml).unwrap();
        let findings = vec![
            at("sarif:x", "ci/a.yml", 1),
            at("sarif:x", "ci/a.yml", 3),
            at("sarif:x", "ci/a.yml", 5),
            at("sarif:x", "ci/missing.yml", 1),
            at("sarif:x", "../a.yml", 1),
        ];
        let w = apply_waivers(&root, findings, &[], &[], None);
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(w.waived.get("sarif:x/r"), Some(&2));
        assert_eq!(ids(&w), ["sarif:x/r@5", "sarif:x/r@1", "sarif:x/r@1", "waivers/no-reason@4"]);
    }

    /// Noon UTC on `date`, as HEAD's commit time would give it.
    fn noon(date: &str) -> Option<i64> {
        day_of(date).map(|d| d * DAY + DAY / 2)
    }

    #[test]
    fn an_expired_waiver_waives_nothing_and_says_so() {
        let file = source("a.ts", &["x(); // tidemark: allow c until 2027-03-01 the cache is optional"]);
        let w = apply_waivers(&nowhere(), vec![at("c", "a.ts", 1)], &[file], &[], noon("2027-03-02"));
        assert!(w.waived.is_empty());
        assert_eq!(ids(&w), ["c/r@1"]);
        let f = w.kept.first().unwrap();
        assert_eq!(f.key, "k", "the key is the unwaived finding's, so the mark knows it");
        assert_eq!(f.message, "m (the waiver expired: it ran until 2027-03-01)");
    }

    #[test]
    fn a_dated_waiver_waives_through_its_day_and_when_the_run_has_no_date() {
        for now in [noon("2027-03-01").map(|t| t + DAY / 2 - 1), noon("2026-12-12"), None] {
            let file = source("a.ts", &["x(); // tidemark: allow c until 2027-03-01 the cache is optional"]);
            let w = apply_waivers(&nowhere(), vec![at("c", "a.ts", 1)], &[file], &[], now);
            assert_eq!(w.waived.get("c/r"), Some(&1), "at {now:?}");
            assert!(w.kept.is_empty());
        }
    }

    #[test]
    fn an_undated_waiver_and_a_reason_that_only_mentions_a_date_never_expire() {
        let file = source(
            "a.ts",
            &[
                "x(); // tidemark: allow c the cache is optional",
                "x(); // tidemark: allow c fixed upstream on 2027-03-01",
                "x(); // tidemark: allow c until the upstream fix lands",
                "x(); // tidemark: allow c until2027-03-01 no space, so a reason",
            ],
        );
        let findings = (1..=4).map(|l| at("c", "a.ts", l)).collect();
        let w = apply_waivers(&nowhere(), findings, &[file], &[], noon("2099-01-01"));
        assert_eq!(w.waived.get("c/r"), Some(&4));
        assert!(w.kept.is_empty());
    }

    #[test]
    fn a_dated_waiver_still_needs_a_reason_and_a_date_that_is_one() {
        let file = source(
            "a.ts",
            &["x(); // tidemark: allow c until 2027-03-01", "x(); // tidemark: allow c until 2027-02-30 why"],
        );
        let w = apply_waivers(&nowhere(), vec![at("c", "a.ts", 1), at("c", "a.ts", 2)], &[file], &[], None);
        assert!(w.waived.is_empty());
        assert_eq!(ids(&w), ["c/r@1", "c/r@2", "waivers/no-reason@1"]);
        assert_eq!(w.kept.get(1).unwrap().message, "m (the waiver waives nothing: 2027-02-30 is not a date)");
    }

    #[test]
    fn an_expiry_is_read_from_the_reason_and_leaves_the_rest_of_it() {
        let w = |text: &str| parse_waiver(text, 1).map(|w| (w.reason, w.until));
        let day = |d: &str| Until::Day(day_of(d).unwrap(), d.to_owned());
        assert_eq!(
            w("/* tidemark: allow c until 2027-03-01 a reason */"),
            Some(("a reason".to_owned(), day("2027-03-01")))
        );
        assert_eq!(w("# tidemark: allow c until 2027-03-01"), Some((String::new(), day("2027-03-01"))));
        assert_eq!(w("# tidemark: allow c until soon"), Some(("until soon".to_owned(), Until::Always)));
        assert_eq!(w("# tidemark: allow c until 27-03-01 x"), Some(("until 27-03-01 x".to_owned(), Until::Always)));
    }

    #[test]
    fn days_are_counted_from_1970_across_leap_years() {
        assert_eq!(day_of("1970-01-01"), Some(0));
        assert_eq!(day_of("2000-03-01"), Some(11_017));
        assert_eq!(day_of("2024-02-29").map(|d| d + 1), day_of("2024-03-01"));
        assert_eq!(day_of("2100-02-29"), None, "1900 and 2100 are not leap years");
        assert_eq!(day_of("2027-13-01"), None);
        assert_eq!(day_of("2027-04-31"), None);
        assert_eq!(day_of("2027-01-00"), None);
    }
}
