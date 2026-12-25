//! Renames (#176): a file that is gone and the new one with its content, so
//! that its recorded debt is moved (`baseline`) or named as the reason for the
//! findings that look new (`check`). What was there is read from git's
//! objects; which file became which is the engine's to say (`engine::renames`).
//!
//! The old content is HEAD's while the rename is not committed. Once it is, it
//! is that of the newest commit that changed the baseline file and still had
//! the old path: the mark was recorded over it. Outside git, or where a
//! shallow clone does not hold that commit, there is no rename to see and
//! everything is as without this: a git that cannot answer is no error here.
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::checks::finding::Finding;
use crate::engine::Error;
use crate::engine::baseline::moves::{Carried, Now, Suspects, apply, suspects};
use crate::engine::baseline::{Baseline, compare, compare_floors, in_files, read_baseline};
use crate::engine::config::{BASELINE_FILE, CONFIG_DIR};
use crate::engine::renames::{Contents, Rename, pair};
use crate::engine::run::RunResult;
use crate::git::{self, Blob, GitError, MAX_BYTES};
use crate::report::Renamed;

/// How many commits of the baseline file to look back through for one that
/// still had the old path: a long branch moves its mark often, and each one
/// lists a whole tree.
const LOOK_BACK: u32 = 20;

/// Whether `rel` is a file, by that very name. A disk that ignores case finds
/// `Foo.js` where only `foo.js` is left, and a link left behind at the old
/// path is not the file: the run reads neither.
fn exists(root: &Path, rel: &str) -> bool {
    let path = root.join(rel);
    if path.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        return true; // a cycle between folders is recorded for a folder
    }
    is_file(&path)
        && path.canonicalize().ok().zip(root.canonicalize().ok()).is_none_or(|(at, root)| {
            at.strip_prefix(root).is_ok_and(|at| at.components().eq(Path::new(rel).components()))
        })
}

fn is_file(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|m| m.is_file())
}

/// What a run found, in the terms the moves are made in.
pub(super) fn now_of(run: &RunResult) -> Now<'_> {
    Now::of(&run.findings, &run.floors, &run.ran)
}

/// The renames behind entries of `was` whose files are gone, against the
/// baseline file's history; none when no entry's is.
fn since_the_mark(root: &Path, run: &RunResult, was: &Baseline) -> Vec<Rename> {
    let Some(why) = suspects(was, &now_of(run), |rel| exists(root, rel)) else { return Vec::new() };
    looked_back(root, &why).unwrap_or_default()
}

fn looked_back(root: &Path, why: &Suspects) -> Result<Vec<Rename>, GitError> {
    let mut search = Search::new(root)?;
    search.at(&git::resolve_commit(root, "HEAD")?)?;
    let mark = format!("{CONFIG_DIR}/{BASELINE_FILE}");
    for (i, commit) in git::commits_of(root, &mark, LOOK_BACK)?.iter().enumerate() {
        // Which file an entry names beside its own is not known here: the
        // commit of the mark itself is then asked, and none before it.
        if why.gone.is_subset(&search.gone) && !(why.crossed && i == 0) {
            break;
        }
        search.at(commit)?;
    }
    Ok(search.found)
}

/// The renames between `commit` and the working tree.
pub(super) fn since(root: &Path, commit: &str) -> Vec<Rename> {
    let search = Search::new(root).and_then(|mut s| s.at(commit).map(|()| s.found));
    search.unwrap_or_default()
}

/// Renames found one old tree at a time.
struct Search<'a> {
    root: &'a Path,
    /// What git tracks or would.
    files: BTreeSet<String>,
    /// The files some tree had that are gone, renamed or not.
    gone: BTreeSet<String>,
    found: Vec<Rename>,
}

impl<'a> Search<'a> {
    fn new(root: &'a Path) -> Result<Search<'a>, GitError> {
        git::prefix_of(root)?;
        Ok(Search { root, files: git::work_files(root)?, gone: BTreeSet::new(), found: Vec::new() })
    }

    /// The files `commit` had that are gone, each with the file that was not
    /// there then and has its content now. A path that was there is no new
    /// file, whatever is in it now: two files swapped are no rename.
    fn at(&mut self, commit: &str) -> Result<(), GitError> {
        let tree = git::tree_of(self.root, commit)?;
        let gone: BTreeMap<&String, &Blob> = tree
            .iter()
            .filter(|(rel, b)| b.regular() && b.size <= MAX_BYTES && !self.gone.contains(*rel) && self.left(rel))
            .collect();
        let fresh = if gone.is_empty() { Contents::new() } else { self.fresh(&tree) };
        if !fresh.is_empty() {
            let oids: BTreeSet<&str> = gone.values().map(|b| b.oid.as_str()).collect();
            let bytes = git::blobs(self.root, &oids.into_iter().collect::<Vec<_>>())?;
            let read = gone.iter().filter_map(|(rel, b)| Some(((*rel).clone(), bytes.get(&b.oid)?.clone())));
            self.found.extend(pair(&read.collect(), &fresh));
        }
        self.gone.extend(gone.into_keys().cloned());
        Ok(())
    }

    /// Whether the file at `rel` is gone. For one git lists, a look is enough;
    /// for one it does not, the disk may be answering for another spelling.
    fn left(&self, rel: &str) -> bool {
        if self.files.contains(rel) { !is_file(&self.root.join(rel)) } else { !exists(self.root, rel) }
    }

    /// The files `tree` did not have, that no rename has taken yet.
    fn fresh(&self, tree: &BTreeMap<String, Blob>) -> Contents {
        let taken: BTreeSet<&str> = self.found.iter().map(|r| r.to.as_str()).collect();
        let mut out = Contents::new();
        for rel in self.files.iter().filter(|rel| !tree.contains_key(*rel) && !taken.contains(rel.as_str())) {
            let path = self.root.join(rel);
            let small = path.symlink_metadata().is_ok_and(|m| m.is_file() && m.len() <= MAX_BYTES);
            // One that cannot be read is one the run did not read either.
            if let Some(bytes) = small.then(|| std::fs::read(&path).ok()).flatten() {
                out.insert(rel.clone(), bytes);
            }
        }
        out
    }
}

/// `baseline`: the mark with each renamed file's debt under its new path, and
/// the renames that carried any. `run`'s findings have their state.
pub(super) fn moved(root: &Path, run: &RunResult, was: Baseline) -> (Baseline, Vec<Carried>) {
    let renames = since_the_mark(root, run, &was);
    if renames.is_empty() {
        return (was, Vec::new());
    }
    let moved = apply(&was, &renames, &now_of(run));
    (moved.baseline, moved.carried)
}

/// How much of the run is above the mark.
fn above(run: &RunResult, was: &Baseline) -> usize {
    let mut findings: Vec<Finding> = run.findings.clone();
    compare(&mut findings, Some(was), Some(&run.ran));
    let fell = compare_floors(&run.floors, Some(was), Some(&run.ran));
    findings.iter().chain(&fell).filter(|f| f.is_new()).count()
}

/// `renames` as a reason for what is above `was`; `mine` limits the mark to
/// the files judged. None that brought nothing the run found.
fn pending(run: &RunResult, was: &Baseline, renames: &[Rename], mine: impl Fn(Baseline) -> Baseline) -> Renamed {
    let after = apply(was, renames, &now_of(run));
    let pending: Vec<Carried> = after.carried.into_iter().filter(|c| c.landed > 0).collect();
    if pending.is_empty() {
        return Renamed::default();
    }
    let explained = above(run, &mine(was.clone())).saturating_sub(above(run, &mine(after.baseline)));
    Renamed { pending, explained, followed: Vec::new() }
}

/// `check` and `report` against the baseline file: the renames it has not
/// followed. Looked for only when something is new (`fresh`), and `was` is the
/// whole mark: an edit hook judges the new file and never sees the old one.
pub(super) fn hint(
    root: &Path,
    run: &RunResult,
    was: Option<&Baseline>,
    fresh: bool,
    changed: Option<&BTreeSet<String>>,
) -> Option<Renamed> {
    let was = was.filter(|_| fresh)?;
    let renames = since_the_mark(root, run, was);
    let found = pending(run, was, &renames, |b| in_files(b, changed));
    (found != Renamed::default()).then_some(found)
}

/// `--base`: the mark at a commit under today's paths. A rename the baseline
/// file has not followed is left where it was, so that `check --base` and
/// `check` fail on it alike and one `tidemark baseline` clears both.
pub(super) fn at_commit(
    root: &Path,
    run: &RunResult,
    was: Baseline,
    renames: &[Rename],
    changed: Option<&BTreeSet<String>>,
) -> Result<(Baseline, Renamed), Error> {
    let now = now_of(run);
    let held = read_baseline(&super::baseline_path(root))?.unwrap_or_default();
    let held: BTreeSet<String> = apply(&held, renames, &now).carried.into_iter().map(|c| c.from).collect();
    let (wait, follow): (Vec<Rename>, Vec<Rename>) = renames.iter().cloned().partition(|r| held.contains(&r.from));
    let after = apply(&was, &follow, &now);
    let mut renamed = pending(run, &after.baseline, &wait, |b| in_files(b, changed));
    renamed.followed = after.carried.into_iter().filter(|c| c.landed > 0).collect();
    Ok((after.baseline, renamed))
}
