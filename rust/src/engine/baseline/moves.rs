//! A renamed file's entries and floors under its new path (#176). The mark
//! moves; it never rises: each entry goes to one key with the count and the
//! measures it had, so what the new file adds is above it, and new.
//!
//! Given which file became which (`engine::renames`), and what the run found:
//! a finding of several files (a copy, a cycle) names the others in its key and
//! may be filed on another of them once a path sorts elsewhere, and which of
//! the keys it can have is the one the run has (`keys`).
use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use super::{Baseline, Entry, ran_check};
use crate::checks::finding::Finding;
use crate::engine::renames::Rename;
use crate::engine::sarif::NO_FILE;

mod keys;

use keys::Paths;

/// What the run found, by baseline key.
pub struct Now<'a> {
    keys: BTreeSet<String>,
    /// `check|rule` of each finding above the mark.
    fresh: BTreeSet<String>,
    /// For a rule that files one finding on one of several files:
    /// `check|rule|key` → the files it is on.
    once: BTreeMap<String, Vec<String>>,
    floors: &'a BTreeMap<String, u64>,
    ran: &'a [String],
}

impl<'a> Now<'a> {
    /// `findings` as `compare` left them, with their state.
    pub fn of(findings: &[Finding], floors: &'a BTreeMap<String, u64>, ran: &'a [String]) -> Now<'a> {
        let mut now = Now { keys: BTreeSet::new(), fresh: BTreeSet::new(), once: BTreeMap::new(), floors, ran };
        for f in findings {
            let rule = format!("{}|{}", f.check, f.rule);
            if keys::filed_once(&rule) && !now.keys.contains(&f.baseline_key()) {
                now.once.entry(format!("{rule}|{}", f.key)).or_default().push(f.file.clone());
            }
            now.keys.insert(f.baseline_key());
            if f.is_new() {
                now.fresh.insert(rule);
            }
        }
        now
    }

    fn ran(&self, key: &str) -> bool {
        ran_check(key, Some(self.ran))
    }
}

/// Why a rename may be behind what a run found.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Suspects {
    /// The files entries and floors are recorded for that are gone.
    pub gone: BTreeSet<String>,
    /// An entry of a finding that names several files is gone while its rule
    /// has a new one: a file it names may have moved, though its own did not.
    pub crossed: bool,
}

/// What in `was` a rename would explain; `None` when nothing would, and git
/// need not be asked. `exists`: whether a path is still a file.
pub fn suspects(was: &Baseline, now: &Now, exists: impl Fn(&str) -> bool) -> Option<Suspects> {
    let files = was.entries.keys().filter_map(|k| k.split('|').nth(2));
    let files: BTreeSet<&str> = files.chain(was.floors.keys().filter_map(|k| k.split('|').nth(1))).collect();
    let gone = files.into_iter().filter(|f| *f != NO_FILE && !exists(f)).map(str::to_owned).collect();
    let crossed = was.entries.keys().any(|k| {
        let rule = keys::rule_of(k);
        keys::names_others(rule) && now.fresh.contains(rule) && !now.keys.contains(k)
    });
    let found = Suspects { gone, crossed };
    (found != Suspects::default()).then_some(found)
}

/// One rename, and how much of the mark went with it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Carried {
    pub from: String,
    pub to: String,
    pub entries: usize,
    pub floors: usize,
    /// Of those, the ones this run found under the new path.
    #[serde(skip)]
    pub landed: usize,
}

pub struct Moved {
    pub baseline: Baseline,
    /// The renames that carried something, by old path.
    pub carried: Vec<Carried>,
}

/// `was` with the entries and floors of each renamed file under its new path.
/// Two that meet on one key leave the stricter: never the sum.
pub fn apply(was: &Baseline, renames: &[Rename], now: &Now) -> Moved {
    let paths = Paths::new(renames);
    let mut carried: Vec<Carried> = renames
        .iter()
        .map(|r| Carried { from: r.from.clone(), to: r.to.clone(), entries: 0, floors: 0, landed: 0 })
        .collect();
    let baseline =
        Baseline { entries: entries(was, &paths, now, &mut carried), floors: floors(was, &paths, now, &mut carried) };
    carried.retain(|c| c.entries + c.floors > 0);
    Moved { baseline, carried }
}

fn entries(was: &Baseline, paths: &Paths, now: &Now, carried: &mut [Carried]) -> BTreeMap<String, Entry> {
    let all = was.entries.iter().map(|(k, e)| (k, keys::moved(k, paths, now, was), e.clone()));
    let (moved, stayed): (Vec<_>, Vec<_>) = all.partition(|(_, to, _)| to.is_some());
    let mut out: BTreeMap<String, Entry> = stayed.into_iter().map(|(k, _, e)| (k.clone(), e)).collect();
    // Onto those that stayed, so that no order of keys decides which wins.
    for ((key, by), e) in moved.into_iter().filter_map(|(_, to, e)| Some((to?, e))) {
        if let Some(c) = carried.get_mut(by) {
            c.entries += 1;
            c.landed += usize::from(now.keys.contains(&key));
        }
        let stricter = out.get(&key).map_or_else(|| e.clone(), |there| there.lower(&e));
        out.insert(key, stricter);
    }
    out
}

fn floors(was: &Baseline, paths: &Paths, now: &Now, carried: &mut [Carried]) -> BTreeMap<String, u64> {
    let mut out: BTreeMap<String, u64> = BTreeMap::new();
    for (k, floor) in &was.floors {
        let mut parts = k.splitn(3, '|');
        let (check, file, key) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""), parts.next().unwrap_or(""));
        let moved = paths.of(file).map(|(by, path)| (by, format!("{check}|{path}|{key}")));
        if let Some((c, to)) = moved.as_ref().and_then(|(by, to)| Some((carried.get_mut(*by)?, to))) {
            c.floors += 1;
            c.landed += usize::from(now.floors.contains_key(to));
        }
        let at = out.entry(moved.map_or_else(|| k.clone(), |(_, to)| to)).or_insert(*floor);
        *at = (*at).max(*floor);
    }
    out
}

#[cfg(test)]
mod tests;
