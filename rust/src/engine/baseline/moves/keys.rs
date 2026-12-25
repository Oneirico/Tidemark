//! What a baseline key becomes when files are renamed. A key names its file,
//! and for a finding of several files the others: their paths are in known
//! places (`NAMED`). The check that wrote the key decides the rest by comparing
//! paths — which of two copies is the later, which member of a cycle comes
//! first — so there are a few keys the entry can have now, and the one the run
//! found is it.
use std::collections::BTreeMap;

use super::Now;
use crate::engine::baseline::Baseline;
use crate::engine::renames::Rename;
use crate::lang;

/// Where a check's key names another file: after the first text, up to the
/// second, or to the end without it.
const NAMED: [(&str, &str, &str); 14] = [
    ("decision-records", "", ""),
    ("decision-records", "stale-enforcement:", ""),
    ("dependencies", "|", ""),
    ("doc-drift", "", ""),
    ("doc-links", "missing-anchor:", "#"),
    ("doc-overlap", "restates ", ""),
    ("doc-overlap", "copies ", ""),
    (DUPLICATION, COPIES, ":"),
    ("error-reporting", "init-missing:", ""),
    ("error-reporting", "sdk-missing:", ":"),
    ("error-reporting", ":", ""),
    ("shapes", " (", ")"),
    ("source-pins", "", ""),
    ("versions", ":", ":"),
];

const DUPLICATION: &str = "duplication";
const COPIES: &str = " copies ";
const CYCLE: &str = "cycles|cycle";

/// The rules that file one finding on one of the files it is about, whichever
/// sorts first: a rename may file it elsewhere, under the same key.
const ONCE: [&str; 10] = [
    CYCLE,
    "dependencies|near-miss",
    "flags|undefined",
    "flags|unread",
    "pairs|unpaired",
    "requirement-ids|untested",
    "shapes|overlap",
    "shapes|spelling",
    "spec-folding|folded",
    "spec-folding|stale",
];

pub(super) fn filed_once(rule: &str) -> bool {
    ONCE.contains(&rule)
}

/// `check|rule`, the head of an entry's key.
pub(super) fn rule_of(entry: &str) -> &str {
    entry.match_indices('|').nth(1).and_then(|(at, _)| entry.get(..at)).unwrap_or(entry)
}

/// Whether a finding of `rule` (`check|rule`) is about more files than its own.
pub(super) fn names_others(rule: &str) -> bool {
    let check = rule.split('|').next().unwrap_or(rule);
    filed_once(rule) || NAMED.iter().any(|(c, _, _)| *c == check)
}

/// The renames, by what a key may call the old file.
pub(super) struct Paths<'a> {
    all: &'a [Rename],
    /// Its path.
    files: BTreeMap<&'a str, usize>,
    /// Its path without the extension, as an import leaves it out.
    stems: BTreeMap<&'a str, usize>,
    /// Its module, as `cycles` names one, and what it is now; or its folder,
    /// which is a member where the check looks for cycles between folders.
    modules: BTreeMap<String, (String, usize)>,
}

fn folder(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}

fn stem(path: &str) -> &str {
    let name = path.rfind('/').map_or(0, |at| at + 1);
    let dot = path.rfind('.').filter(|at| *at > name);
    dot.and_then(|at| path.get(..at)).unwrap_or(path)
}

fn module(path: &str) -> Option<String> {
    Some((lang::pack_of(path)?.caps.modules?.module_id?)(path))
}

/// Each module that moved, and what it is now; a folder counts as one unless
/// a module has its name.
fn modules(all: &[Rename]) -> BTreeMap<String, (String, usize)> {
    let renames = || all.iter().enumerate();
    let named = renames().filter_map(|(i, r)| Some((module(&r.from)?, (module(&r.to)?, i))));
    let folders = renames().map(|(i, r)| (folder(&r.from).to_owned(), (folder(&r.to).to_owned(), i)));
    let moved = |(from, (to, _)): &(String, (String, usize))| from != to && !from.is_empty() && !to.is_empty();
    // The last of one name is kept: the modules go after the folders.
    folders.filter(moved).chain(named).collect()
}

impl<'a> Paths<'a> {
    pub(super) fn new(all: &'a [Rename]) -> Paths<'a> {
        let by = |name: fn(&'a str) -> &'a str| all.iter().enumerate().map(move |(i, r)| (name(&r.from), i));
        Paths { all, files: by(|p| p).collect(), stems: by(stem).collect(), modules: modules(all) }
    }

    /// Which rename took `path` away, and where it is now.
    pub(super) fn of(&self, path: &str) -> Option<(usize, &'a str)> {
        let i = *self.files.get(path)?;
        self.all.get(i).map(|r| (i, r.to.as_str()))
    }

    /// Which rename brought `path`.
    fn to(&self, path: &str) -> Option<usize> {
        self.all.iter().position(|r| r.to == path)
    }

    /// `path`, as an import resolves to it, where it is now.
    fn target(&self, path: &str) -> String {
        if let Some((_, to)) = self.of(path) {
            return to.to_owned();
        }
        let r = self.stems.get(path).and_then(|i| self.all.get(*i));
        r.map_or(path, |r| stem(&r.to)).to_owned()
    }
}

/// `check|rule|file|key`, apart.
struct Parts<'k> {
    rule: &'k str,
    file: &'k str,
    key: &'k str,
}

/// The key `entry` has after the renames, and which of them moved it; `None`
/// when none did.
pub(super) fn moved(entry: &str, paths: &Paths, now: &Now, was: &Baseline) -> Option<(String, usize)> {
    let rule = rule_of(entry);
    let (file, key) = entry.get(rule.len() + 1..)?.split_once('|')?;
    let parts = Parts { rule, file, key };
    let own = paths.of(file);
    // Found as it is recorded: whatever it names, it did not move.
    if own.is_none() && (now.keys.contains(entry) || !names_others(rule)) {
        return None;
    }
    let first = renamed(&parts, paths);
    let all = [first.clone(), kept(&parts, own), respelt(&parts, own, paths), swapped(&parts, paths)];
    let mut all = all.into_iter().flatten().chain(elsewhere(&parts, paths, now));
    // One the mark already holds has a count of its own.
    let found = all.find(|(k, _)| now.keys.contains(k) && !was.entries.contains_key(k));
    // Not found: the debt is paid, or the check did not run. Then the path is
    // all there is to go by, and an entry whose own file stayed keeps its key
    // if its check ran, for it fell where it was.
    found.or_else(|| first.filter(|_| own.is_some() || !now.ran(entry)))
}

type Candidate = Option<(String, usize)>;

/// Each path the key names, where it is now.
fn renamed(p: &Parts, paths: &Paths) -> Candidate {
    let own = paths.of(p.file);
    let (mut key, mut by) = (p.key.to_owned(), None);
    if let Some((from, to, i)) = named(p, paths) {
        key.replace_range(from, to);
        by = Some(i);
    }
    let by = own.map(|(i, _)| i).or(by)?;
    Some((format!("{}|{}|{key}", p.rule, own.map_or(p.file, |(_, to)| to)), by))
}

/// The other file the key names, if it was renamed: where in the key, and what to.
fn named<'a>(p: &Parts, paths: &Paths<'a>) -> Option<(std::ops::Range<usize>, &'a str, usize)> {
    let check = p.rule.split('|').next()?;
    NAMED.iter().filter(|(c, _, _)| *c == check).find_map(|(_, open, close)| {
        let start = p.key.find(open)? + open.len();
        let rest = p.key.get(start..)?;
        let len = if close.is_empty() { rest.len() } else { rest.find(close).unwrap_or(rest.len()) };
        let (i, to) = paths.of(rest.get(..len)?)?;
        Some((start..start + len, to, i))
    })
}

/// The file renamed, the key as it was.
fn kept(p: &Parts, own: Option<(usize, &str)>) -> Candidate {
    own.map(|(i, to)| (format!("{}|{to}|{}", p.rule, p.key), i))
}

/// The file's own relative import, as it is written from the new folder
/// (`../db/x` is `../../db/x` one folder down): `layers`, `deferred-imports`
/// and `test-mocks` keep the import as the code spells it.
fn respelt(p: &Parts, own: Option<(usize, &str)>, paths: &Paths) -> Candidate {
    let (i, to) = own?;
    let at = p.key.rfind('|').map_or(0, |at| at + 1);
    let (head, spec) = (p.key.get(..at)?, p.key.get(at..)?);
    if !(spec.starts_with("./") || spec.starts_with("../")) {
        return None;
    }
    let target = paths.target(&joined(folder(p.file), spec)?);
    Some((format!("{}|{to}|{head}{}", p.rule, relative(folder(to), &target)), i))
}

/// `spec` from `dir`; `None` when it leaves the root.
fn joined(dir: &str, spec: &str) -> Option<String> {
    let mut out: Vec<&str> = dir.split('/').filter(|s| !s.is_empty()).collect();
    for part in spec.split('/') {
        match part {
            "" | "." => {}
            ".." => drop(out.pop()?),
            name => out.push(name),
        }
    }
    Some(out.join("/"))
}

fn relative(dir: &str, path: &str) -> String {
    let dirs: Vec<&str> = dir.split('/').filter(|s| !s.is_empty()).collect();
    let parts: Vec<&str> = path.split('/').collect();
    let common = dirs.iter().zip(&parts).take_while(|(a, b)| a == b).count();
    let up = dirs.len() - common;
    let down = parts.get(common..).unwrap_or_default().join("/");
    if up == 0 { format!("./{down}") } else { "../".repeat(up) + &down }
}

/// The same pair filed on its other side: the later of two copies is the one
/// reported, and a new path may no longer be the later.
fn swapped(p: &Parts, paths: &Paths) -> Candidate {
    let at = |path: &str| paths.of(path).map_or_else(|| path.to_owned(), |(_, to)| to.to_owned());
    let by = |other: &str| paths.of(p.file).or_else(|| paths.of(other)).map(|(i, _)| i);
    if let Some(other) = p.key.strip_prefix("restates ").filter(|_| p.rule == "doc-overlap|restated") {
        return Some((format!("{}|{}|restates {}", p.rule, at(other), at(p.file)), by(other)?));
    }
    if let (true, Some((names, other))) = (p.rule.starts_with("shapes|"), p.key.split_once(" (")) {
        let other = other.strip_suffix(')')?;
        return Some((format!("{}|{}|{names} ({})", p.rule, at(other), at(p.file)), by(other)?));
    }
    if !p.rule.starts_with(DUPLICATION) {
        return None;
    }
    let (pair, hash) = p.key.rsplit_once(" #")?;
    let (here, there) = pair.split_once(COPIES)?;
    let (other, name) = there.split_once(':')?;
    let key = format!("{name}{COPIES}{}:{here} #{hash}", at(p.file));
    Some((format!("{}|{}|{key}", p.rule, at(other)), by(other)?))
}

/// The finding a rule files once, on whichever file it is now, when a rename
/// is why: the file it was on moved, a member of the cycle did, or the file it
/// is on now is a renamed one. Only where one file has it.
fn elsewhere(p: &Parts, paths: &Paths, now: &Now) -> Candidate {
    let (key, member) = if p.rule == CYCLE { members(p.key, paths) } else { (p.key.to_owned(), None) };
    let [file] = now.once.get(&format!("{}|{key}", p.rule))?.as_slice() else { return None };
    let by = paths.of(p.file).map(|(i, _)| i).or(member).or_else(|| paths.to(file))?;
    Some((format!("{}|{file}|{key}", p.rule), by))
}

/// A cycle's members as they are now, sorted as the check sorts them.
fn members(key: &str, paths: &Paths) -> (String, Option<usize>) {
    let mut by = None;
    let mut all: Vec<&str> = Vec::new();
    for m in key.split(',') {
        match paths.modules.get(m) {
            Some((to, i)) => {
                by = by.or(Some(*i));
                all.push(to);
            }
            None => all.push(m),
        }
    }
    all.sort_unstable();
    (all.join(","), by)
}
