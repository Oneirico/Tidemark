//! Renames (#176) in the reports: which file became which, how many of the new
//! findings are its recorded debt, and the one command that moves it.
use serde::Serialize;

use super::{View, plural};
use crate::engine::baseline::moves::Carried;

/// What renames have to do with a run.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Renamed {
    /// Renames whose debt the baseline file still holds under the old path.
    pub pending: Vec<Carried>,
    /// How many of the new findings are that debt.
    pub explained: usize,
    /// `--base`: renames since the commit, whose mark was read under the new path.
    pub followed: Vec<Carried>,
}

// A renamed folder is one rename to a person, however many files it holds.
const MAX_SHOWN: usize = 20;

/// `from -> to` of each, a long list cut.
pub(super) fn listed(carried: &[Carried], show: impl Fn(&str) -> String) -> Vec<String> {
    let mut lines: Vec<String> =
        carried.iter().take(MAX_SHOWN).map(|c| format!("{} -> {}", show(&c.from), show(&c.to))).collect();
    if carried.len() > MAX_SHOWN {
        lines.push(format!("…and {} more", carried.len() - MAX_SHOWN));
    }
    lines
}

/// How much of what is new the renames explain, and what to run.
pub(super) fn cure(renamed: &Renamed, fresh: usize) -> String {
    let n = renamed.explained;
    let part = match n {
        0 => "None of what is new is only that debt, but its mark goes with the file".to_owned(),
        _ if n >= fresh => {
            format!("The {fresh} new finding{} {} that debt", plural(fresh), if fresh == 1 { "is" } else { "are" })
        }
        _ => format!("{n} of the {fresh} new findings {} that debt, the rest new", if n == 1 { "is" } else { "are" }),
    };
    format!("{part}: run `tidemark baseline` to move it, and commit .tidemark/baseline.json.")
}

/// The lines of the text report; none when no rename matters.
pub(super) fn renamed_text(view: &View) -> Vec<String> {
    let Some(renamed) = view.renamed else { return Vec::new() };
    let mut lines = Vec::new();
    if !renamed.followed.is_empty() {
        let n = renamed.followed.len();
        lines.push(format!("  {n} file{} renamed since then, judged by the mark of the old path:", plural(n)));
        lines.extend(listed(&renamed.followed, str::to_owned).into_iter().map(|l| format!("    {l}")));
    }
    if !renamed.pending.is_empty() {
        lines.push("  Renamed, and the baseline still holds the debt under the old path:".to_owned());
        lines.extend(listed(&renamed.pending, str::to_owned).into_iter().map(|l| format!("    {l}")));
        lines.push(format!("  {}", cure(renamed, view.fresh().len())));
    }
    lines
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::super::fixture::{finding, view};
    use super::super::{json, markdown, sarif, text};
    use super::*;
    use crate::checks::finding::Severity;

    fn carried(from: &str, to: &str) -> Carried {
        Carried { from: from.to_owned(), to: to.to_owned(), entries: 1, floors: 0, landed: 1 }
    }

    #[test]
    fn a_pending_rename_is_named_with_its_share_of_what_is_new_and_the_command() {
        let fs = [finding(Severity::High, "b.js", 3, true), finding(Severity::High, "c.js", 3, true)];
        let (ran, waived) = (vec!["parse".to_owned()], BTreeMap::new());
        let renamed = Renamed { pending: vec![carried("a|x.js", "b.js")], explained: 1, followed: Vec::new() };
        let mut v = view(&fs, &ran, &waived, true);
        assert!(!text(&v).contains("Renamed") && !json(&v).contains("renames") && !markdown(&v).contains("Renamed"));
        let plain = sarif(&v);
        v.renamed = Some(&renamed);
        let out = text(&v);
        assert!(out.contains(
            "    a|x.js -> b.js\n  1 of the 2 new findings is that debt, the rest new: run `tidemark baseline`"
        ));
        assert!(out.contains("FAIL: 2 new findings"));
        let md = markdown(&v);
        assert!(md.contains("- a\\|x.js -> b.js") && md.contains("1 of the 2 new findings"), "{md}");
        let j: serde_json::Value = serde_json::from_str(&json(&v)).unwrap();
        assert_eq!(j["renames"]["pending"][0]["from"], "a|x.js");
        assert_eq!(j["renames"]["explained"], 1);
        assert_eq!(sarif(&v), plain);
    }

    #[test]
    fn a_long_list_of_renames_is_cut() {
        let many: Vec<Carried> = (0..25).map(|i| carried(&format!("a/{i}"), &format!("b/{i}"))).collect();
        let lines = listed(&many, str::to_owned);
        assert_eq!((lines.len(), lines.last().map(String::as_str)), (21, Some("…and 5 more")));
    }
}
