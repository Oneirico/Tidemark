//! `tidemark: allow <check> <reason>` on the line, or alone on the line above,
//! waives that check there. The reason is required: a waiver nobody can read
//! later is an escape hatch, and counting those is half of what Tidemark is for.
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Component, Path};
use std::sync::LazyLock;

use regex::Regex;

use crate::checks::context::SourceFile;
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

struct Waiver {
    check: String,
    reason: String,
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
    Some(Waiver { check, reason: reason.to_owned(), line })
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
/// finding for each waiver without a reason. `files` are the run's; a finding
/// in another file (an imported tool's, in a YAML) is read from `root`.
pub fn apply_waivers(root: &Path, findings: Vec<Finding>, files: &[SourceFile]) -> Waived {
    let by_rel: HashMap<&str, &SourceFile> = files.iter().map(|f| (f.rel.as_str(), f)).collect();
    let mut outside: HashMap<String, Option<Vec<String>>> = HashMap::new();
    let mut kept = Vec::new();
    let mut waived = BTreeMap::new();
    // Insertion order, deduplicated: several findings may share one bare waiver.
    let mut unreasoned: Vec<(String, u32)> = Vec::new();
    let mut seen = HashSet::new();
    for f in findings {
        // A finding about the whole file has no line to waive it on.
        let w = if f.line == 0 {
            None
        } else if let Some(sf) = by_rel.get(f.file.as_str()) {
            waiver_at(&sf.raw, Some(sf.code()), f.line)
        } else {
            let raw = outside.entry(f.file.clone()).or_insert_with(|| read_outside(root, &f.file));
            raw.as_deref().and_then(|raw| waiver_at(raw, None, f.line))
        };
        match w {
            Some(w) if w.check == f.check && !w.reason.is_empty() => {
                *waived.entry(format!("{}/{}", f.check, f.rule)).or_insert(0) += 1;
                continue;
            }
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
        let w = apply_waivers(&nowhere(), vec![at("c", "a.ts", 1), at("c", "a.ts", 2), at("c", "a.ts", 2)], &[file]);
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
        let w = apply_waivers(&nowhere(), vec![at("c", "a.ts", 1), at("c", "a.ts", 2)], &[file]);
        assert!(w.waived.is_empty());
        assert_eq!(ids(&w), ["c/r@1", "c/r@2"]);
    }

    #[test]
    fn a_waiver_alone_on_the_line_above_waives_the_next_line() {
        let file =
            source("a.ts", &["// tidemark: allow c a reason", "const a = x;", "// tidemark: allow c", "const b = x;"]);
        let w = apply_waivers(&nowhere(), vec![at("c", "a.ts", 2), at("c", "a.ts", 4)], &[file]);
        assert_eq!(w.waived.get("c/r"), Some(&1));
        assert_eq!(ids(&w), ["c/r@4", "waivers/no-reason@3"]);
    }

    #[test]
    fn a_waiver_trailing_a_line_of_code_does_not_cover_the_next_line() {
        let file = source("a.ts", &["const a = x; // tidemark: allow c a reason", "const b = x;"]);
        let w = apply_waivers(&nowhere(), vec![at("c", "a.ts", 2)], &[file]);
        assert!(w.waived.is_empty());
        assert_eq!(ids(&w), ["c/r@2"]);
    }

    #[test]
    fn a_finding_about_the_whole_file_is_never_waived() {
        let file = source("a.ts", &["// tidemark: allow c a reason"]);
        let w = apply_waivers(&nowhere(), vec![at("c", "a.ts", 0), at("c", "a.ts", 1)], &[file]);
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
        let w = apply_waivers(&root, findings, &[]);
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(w.waived.get("sarif:x/r"), Some(&2));
        assert_eq!(ids(&w), ["sarif:x/r@5", "sarif:x/r@1", "sarif:x/r@1", "waivers/no-reason@4"]);
    }
}
