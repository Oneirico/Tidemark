//! What changed under the documents since each last changed (#19), read from
//! git once for `doc-drift`, as `ages` are for the checks that weigh an age:
//! a check runs no process. Which documents, and which files each names, is
//! the check's own reading (`doc_drift::reads`, `doc_drift::named`), done here
//! first over the working tree so that only those files' history is read.
//! The check reads them again from the run and judges only what it finds.
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::checks::context::{Edit, History, MAX_BYTES};
use crate::checks::doc_drift::{self, ID};
use crate::checks::documents::is_markdown;
use crate::engine::config::{CheckSetting, Config};
use crate::git::{self, Dated, GitError, Touch};
use crate::lang::markdown;

#[cfg(test)]
mod tests;

/// The history, or `None` when `doc-drift` does not run or git cannot say:
/// outside a repository, or before its first commit, nothing has drifted.
pub(super) fn history_for(root: &Path, config: &Config, only: Option<&[String]>) -> Option<History> {
    if only.is_some_and(|ids| !ids.iter().any(|i| i == ID)) {
        return None;
    }
    let CheckSetting::On { settings, .. } = config.check(ID) else { return None };
    let files = git::repository_files(root).ok()??;
    let code: BTreeSet<String> = files.iter().filter(|rel| !is_markdown(rel)).cloned().collect();
    let mut named = BTreeMap::new();
    for rel in files.iter().filter(|rel| is_markdown(rel) && doc_drift::reads(&config.documents, &settings, rel)) {
        let Some(text) = read(root, rel) else { continue };
        let paths: BTreeSet<String> = doc_drift::named(rel, &markdown::read(&text), &code).into_keys().collect();
        if !paths.is_empty() {
            named.insert(rel.clone(), paths);
        }
    }
    history(root, &named).ok()
}

fn read(root: &Path, rel: &str) -> Option<String> {
    let path = root.join(rel);
    let small = std::fs::metadata(&path).is_ok_and(|m| m.len() <= MAX_BYTES);
    small.then(|| std::fs::read_to_string(&path).ok()).flatten()
}

/// `named`: document → the files it names. One `log` over all of them gives
/// the commits their numbers; then, per file, the blobs of each commit after
/// the earliest document that names it, read once.
pub(super) fn history(root: &Path, named: &BTreeMap<String, BTreeSet<String>>) -> Result<History, GitError> {
    let mut out = History::default();
    if named.is_empty() {
        return Ok(out);
    }
    let all: BTreeSet<&str> =
        named.iter().flat_map(|(doc, paths)| paths.iter().chain([doc])).map(String::as_str).collect();
    let commits = git::dated_touches(root, "HEAD", &all.into_iter().collect::<Vec<_>>())?;
    for (n, commit) in commits.iter().enumerate() {
        out.last.extend(named.keys().filter(|doc| commit.files.contains_key(*doc)).map(|doc| (doc.clone(), n)));
    }
    for (path, last) in earliest(named, &out.last) {
        let touches = after(&commits, last, path);
        if let Some((edits, lines)) = weighed(root, &touches)? {
            out.edits.insert(path.to_owned(), edits);
            out.lines.insert(path.to_owned(), lines);
        }
    }
    Ok(out)
}

/// Per file named, the earliest last commit of the documents that name it:
/// what is read of its history starts after that.
fn earliest<'n>(
    named: &'n BTreeMap<String, BTreeSet<String>>,
    last: &BTreeMap<String, usize>,
) -> BTreeMap<&'n str, usize> {
    let mut from: BTreeMap<&str, usize> = BTreeMap::new();
    for (doc, paths) in named {
        let Some(&at) = last.get(doc) else { continue };
        for path in paths {
            from.entry(path).and_modify(|n| *n = (*n).min(at)).or_insert(at);
        }
    }
    from
}

/// Each touch's lines changed, and the file's lines after the newest; `None`
/// without a touch.
fn weighed(root: &Path, touches: &[(usize, &Touch)]) -> Result<Option<(Vec<Edit>, u64)>, GitError> {
    let Some((_, newest)) = touches.last() else { return Ok(None) };
    let oids: BTreeSet<&str> =
        touches.iter().flat_map(|(_, t)| [&t.before, &t.after]).flatten().map(String::as_str).collect();
    let blobs = git::blobs(root, &oids.into_iter().collect::<Vec<_>>())?;
    let text = |oid: &Option<String>| match oid {
        None => Some(String::new()),
        Some(oid) => blobs.get(oid).map(|b| String::from_utf8_lossy(b).into_owned()),
    };
    // A blob git would not hand over (too large, missing from a partial
    // clone): the commit changed the file, by how much is unknown.
    let weigh = |t: &Touch| text(&t.before).zip(text(&t.after)).map_or(1, |(was, now)| changed(&was, &now));
    let edits = touches.iter().map(|(at, t)| Edit { at: *at, lines: weigh(t) }).collect();
    let lines = text(&newest.after).map_or(0, |now| u64::try_from(normal(&now).len()).unwrap_or(u64::MAX));
    Ok(Some((edits, lines)))
}

/// The commits numbered after `last` that touched `path`, with what they did to it.
fn after<'c>(commits: &'c [Dated], last: usize, path: &str) -> Vec<(usize, &'c Touch)> {
    let later = commits.iter().enumerate().skip(last.saturating_add(1));
    later.filter_map(|(n, c)| c.files.get(path).map(|t| (n, t))).collect()
}

/// A text's lines with their whitespace taken out, blank ones left out: two
/// texts that differ only in spacing, indentation or blank lines are equal.
fn normal(text: &str) -> Vec<String> {
    let squeezed = text.lines().map(|l| l.chars().filter(|c| !c.is_whitespace()).collect::<String>());
    squeezed.filter(|l| !l.is_empty()).collect()
}

/// Lines added and removed from `was` to `now`, as multisets of `normal`
/// lines: a moved line is not counted, a reformatted one is not either.
pub(super) fn changed(was: &str, now: &str) -> u64 {
    let mut count: BTreeMap<String, i64> = BTreeMap::new();
    for line in normal(was) {
        *count.entry(line).or_default() -= 1;
    }
    for line in normal(now) {
        *count.entry(line).or_default() += 1;
    }
    count.values().map(|n| n.unsigned_abs()).sum()
}
