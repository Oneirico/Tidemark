//! Files that keep changing in the same commits (#147). Where no import
//! joins two of them, they share something the code does not say: a copied
//! rule, a format, a list kept in step by hand. Report only, from the commits
//! the hotspots of `--since` are counted from; it never gates.
use std::cmp::Ordering;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::Path;

use super::git_error;
use crate::checks::context::SourceFile;
use crate::checks::documents::is_markdown;
use crate::checks::glob::matches_any;
use crate::checks::machine_written::{generated, upkeep};
use crate::checks::parallel;
use crate::engine::Error;
use crate::engine::config::{CONFIG_DIR, Config};
use crate::engine::impact::links::{Link, Tree, links};
use crate::engine::run::RunResult;
use crate::git::{self, Commit, MAX_BYTES};
use crate::report::{Coupled, Coupling, Pair};

/// A commit that touched more paths than this is a sweep (a format, a rename,
/// a release): it says nothing of any two of its files. It also bounds the
/// work: a commit's pairs grow with the square of its files.
const MAX_FILES: usize = 50;
/// Fewer commits together than this are a coincidence, or one piece of work.
const MIN_COMMITS: u32 = 4;
/// The share, in percent, of each file's own commits that changed both.
const MIN_SHARE: u32 = 50;

/// Two files, and the commits that changed both and each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Together<'a> {
    pub files: [&'a str; 2],
    pub both: u32,
    pub each: [u32; 2],
}

impl Together<'_> {
    fn most(&self) -> u32 {
        self.each.into_iter().max().unwrap_or(0)
    }

    /// The commits together, times the lower of the two shares: many commits
    /// and a tight pair both count. Compared without dividing.
    fn stronger(&self, other: &Together) -> Ordering {
        let square = |t: &Together| u64::from(t.both) * u64::from(t.both);
        (square(self) * u64::from(other.most())).cmp(&(square(other) * u64::from(self.most())))
    }
}

/// The files a commit changed: not one whose bytes are as they were (its mode
/// changed), nor one that only moved here from another path.
fn edited(commit: &Commit) -> Vec<&str> {
    let gone: HashSet<&str> =
        commit.values().filter(|t| t.after.is_none()).filter_map(|t| t.before.as_deref()).collect();
    let moved = |before: &Option<String>, after: &str| before.is_none() && gone.contains(after);
    commit
        .iter()
        .filter(|(_, t)| t.after.as_deref().is_some_and(|after| t.before != t.after && !moved(&t.before, after)))
        .map(|(path, _)| path.as_str())
        .collect()
}

/// What `history` says of the files `wanted` keeps.
pub(super) struct Counted<'a> {
    /// The commits counted, and those left out as sweeps.
    pub commits: u32,
    pub sweeps: u32,
    /// Strongest first, then by path.
    pub pairs: Vec<Together<'a>>,
}

pub(super) fn count<'a>(history: &'a [Commit], wanted: &dyn Fn(&str) -> bool) -> Counted<'a> {
    let (kept, sweeps): (Vec<&Commit>, Vec<&Commit>) =
        history.iter().filter(|c| !c.is_empty()).partition(|c| c.len() <= MAX_FILES);
    let edits: Vec<Vec<&str>> = kept.iter().map(|c| edited(c)).collect();
    let mut alone: HashMap<&str, u32> = HashMap::new();
    for path in edits.iter().flatten() {
        *alone.entry(path).or_default() += 1;
    }
    // A file with too few commits is in no pair: leaving it out first keeps
    // the pairs held in memory few on a long history.
    alone.retain(|path, n| *n >= MIN_COMMITS && wanted(path));
    let mut both: HashMap<(&str, &str), u32> = HashMap::new();
    for files in &edits {
        let files: Vec<&str> = files.iter().copied().filter(|p| alone.contains_key(p)).collect();
        for (i, a) in files.iter().enumerate() {
            for b in files.iter().skip(i + 1) {
                *both.entry((a, b)).or_default() += 1;
            }
        }
    }
    let each = |path: &str| alone.get(path).copied().unwrap_or(0);
    let mut pairs: Vec<Together> = both
        .into_iter()
        .map(|((a, b), both)| Together { files: [a, b], both, each: [each(a), each(b)] })
        .filter(|t| t.both >= MIN_COMMITS && t.both * 100 >= t.most() * MIN_SHARE)
        .collect();
    pairs.sort_by(|x, y| y.stronger(x).then_with(|| x.files.cmp(&y.files)));
    let size = |v: &[&Commit]| u32::try_from(v.len()).unwrap_or(u32::MAX);
    Counted { commits: size(&kept), sweeps: size(&sweeps), pairs }
}

/// Whether a file's changes say something of the code, by its name: not a
/// test (it changes with what it tests), a document, or upkeep.
fn by_name(path: &str, config: &Config) -> bool {
    let test = matches_any(path, &config.tests) || matches_any(path, &config.impact.tests);
    let own = path.split('/').any(|part| part == CONFIG_DIR);
    !test && !own && !is_markdown(path) && !upkeep(path)
}

/// Whether a person wrote the file, by its text: not a generator's, and text
/// at all. One no pack reads is read here, as few are left to ask about.
fn by_hand(root: &Path, path: &str, sources: &HashMap<&str, &SourceFile>) -> bool {
    if let Some(f) = sources.get(path) {
        return !generated(f.raw.iter().map(String::as_str));
    }
    let abs = root.join(path);
    let small = abs.symlink_metadata().is_ok_and(|m| m.is_file() && m.len() <= MAX_BYTES);
    small && std::fs::read_to_string(abs).is_ok_and(|text| !generated(text.lines()))
}

/// The pairs of files the run reads that changed together in `history`.
pub(super) fn coupling(
    root: &Path,
    within: &BTreeSet<String>,
    run: &RunResult,
    history: &[Commit],
) -> Result<Coupling, Error> {
    let mut out = Coupling::new(MAX_FILES, MIN_COMMITS, MIN_SHARE);
    if git::is_shallow(root).map_err(git_error)? {
        out.not_counted = Some("a shallow clone: its history is cut off, so fetch all of it (fetch-depth: 0)");
        return Ok(out);
    }
    let sources: HashMap<&str, &SourceFile> = run.sources.iter().map(|f| (f.rel.as_str(), f)).collect();
    let read: HashSet<&str> = run.others.iter().map(String::as_str).chain(sources.keys().copied()).collect();
    let counted = count(history, &|path| read.contains(path) && by_name(path, &run.config));
    (out.commits, out.sweeps) = (counted.commits, counted.sweeps);
    let files: BTreeSet<&str> = counted.pairs.iter().flat_map(|t| t.files).collect();
    let written: HashSet<&str> = files.into_iter().filter(|path| by_hand(root, path, &sources)).collect();
    let pairs: Vec<Together> =
        counted.pairs.into_iter().filter(|t| t.files.iter().all(|f| written.contains(f))).collect();
    let tree: Vec<String> = within.iter().cloned().collect();
    let input = Tree {
        files: &run.sources,
        tree: &tree,
        manifests: &crate::cli::impact::manifests(root, &tree),
        roots: &run.config.impact.roots,
        workers: parallel::workers(None),
    };
    let asked: Vec<(&str, &str)> = pairs.iter().map(|t| (t.files[0], t.files[1])).collect();
    out.pairs = pairs.iter().zip(links(&input, &asked)).map(|(t, link)| pair(t, link)).collect();
    Ok(out)
}

fn pair(t: &Together, link: Link) -> Pair {
    let [a, b] = t.files;
    let [x, y] = t.each;
    let (link, through) = match link {
        Link::Import => ("import", None),
        Link::Through(via) => ("indirect", Some(via)),
        Link::None => ("none", None),
        Link::Unknown => ("unknown", None),
    };
    Pair { commits: t.both, files: [Coupled::new(a, t.both, x), Coupled::new(b, t.both, y)], link, through }
}

#[cfg(test)]
mod tests;
