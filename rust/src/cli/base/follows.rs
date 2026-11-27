//! Tests that follow the code (#94): a test file whose assertion literals are
//! rewritten in nearly every commit since the base that changes its subject
//! pins what the code does today, not what it should do. Report only, from
//! git's objects as hotspots are; it never gates.
use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use crate::checks::context::{PARSE_BUDGET, SourceFile};
use crate::git::{self, Commit, GitError};
use crate::lang::{self, Pack, gates::assertion_literals};
use crate::report::Follows;

/// Fewer of the subject's commits than this say nothing about a habit.
const MIN_COMMITS: u32 = 3;
/// The share, in tenths, of those commits that rewrote the test's literals.
const SHARE_TENTHS: u32 = 9;

/// What marks a file name as a test's, taken off to find what it tests.
const SUFFIXES: &[&str] = &[".test", ".spec", "_test", "_spec", "-test", "-spec"];
const PREFIXES: &[&str] = &["test_", "test-"];

fn split(rel: &str) -> (&str, &str) {
    let (dir, name) = rel.rsplit_once('/').unwrap_or(("", rel));
    (dir, name.rsplit_once('.').map_or(name, |(stem, _)| stem))
}

/// `a.test.js`, `test_a.py`, `a_test.jl` → `a`; `None` when nothing marks it.
fn tested_stem(rel: &str) -> Option<&str> {
    let (_, stem) = split(rel);
    let cut = SUFFIXES.iter().find_map(|s| stem.strip_suffix(s));
    let cut = cut.or_else(|| PREFIXES.iter().find_map(|p| stem.strip_prefix(p)));
    cut.filter(|s| !s.is_empty())
}

/// How many leading directories two directories share.
fn shared(a: &str, b: &str) -> usize {
    a.split('/').zip(b.split('/')).take_while(|(x, y)| x == y && !x.is_empty()).count()
}

/// The source a test file tests: of the same language, its name without the
/// test's mark, nearest by directory. Two as near are no answer: a guess
/// would report a test against code it never saw.
fn subject_of<'a>(test: &SourceFile, sources: &'a [SourceFile]) -> Option<&'a SourceFile> {
    let stem = tested_stem(&test.rel)?;
    let (dir, _) = split(&test.rel);
    let same = |f: &&SourceFile| !f.is_test && std::ptr::eq(f.pack, test.pack) && split(&f.rel).1 == stem;
    let mut near: Vec<(usize, &SourceFile)> =
        sources.iter().filter(same).map(|f| (shared(dir, split(&f.rel).0), f)).collect();
    near.sort_by_key(|(n, _)| std::cmp::Reverse(*n));
    match near.as_slice() {
        [(a, f), (b, _), ..] if a > b => Some(*f),
        [(_, f)] => Some(*f),
        _ => None,
    }
}

/// Each test file whose language can say what it asserts, with its subject.
fn pairs(sources: &[SourceFile]) -> Vec<(&SourceFile, &SourceFile)> {
    let asserts =
        |f: &SourceFile| f.parsed().tree.as_ref().is_some_and(|t| assertion_literals(f.pack, t, &f.text).is_some());
    sources.iter().filter(|f| f.is_test && asserts(f)).filter_map(|t| subject_of(t, sources).map(|s| (t, s))).collect()
}

/// A version's assertion literals, sorted: their order is no change. `None`
/// when the blob could not be read or parsed — not known to have changed.
fn pinned(pack: &Pack, rel: &str, blob: Option<&String>, bytes: &HashMap<String, Vec<u8>>) -> Option<Vec<String>> {
    let Some(oid) = blob else { return Some(Vec::new()) };
    let text = std::str::from_utf8(bytes.get(oid)?).ok()?;
    let parsed = lang::parse(pack, rel, text, PARSE_BUDGET);
    let mut lits = assertion_literals(pack, parsed.tree.as_ref()?, text)?;
    lits.sort();
    Some(lits)
}

/// Of the commits that touched `subject`: how many, and how many of them
/// rewrote `test`'s assertion literals.
pub(super) fn tally(
    history: &[Commit],
    test: (&Pack, &str),
    subject: &str,
    bytes: &HashMap<String, Vec<u8>>,
) -> (u32, u32) {
    let (pack, rel) = test;
    let mut commits = 0;
    let mut followed = 0;
    for commit in history.iter().filter(|c| c.contains_key(subject)) {
        commits += 1;
        let Some(t) = commit.get(rel) else { continue };
        let before = pinned(pack, rel, t.before.as_ref(), bytes);
        let after = pinned(pack, rel, t.after.as_ref(), bytes);
        if before.is_some() && after.is_some() && before != after {
            followed += 1;
        }
    }
    (commits, followed)
}

/// Whether a tally is a test that follows its code.
pub(super) fn follows_code(commits: u32, followed: u32) -> bool {
    commits >= MIN_COMMITS && followed * 10 >= commits * SHARE_TENTHS
}

/// The test files that follow their subject since `commit`, most commits first.
pub(super) fn follows(root: &Path, commit: &str, sources: &[SourceFile]) -> Result<Vec<Follows>, GitError> {
    let pairs = pairs(sources);
    if pairs.is_empty() {
        return Ok(Vec::new());
    }
    let history = git::touches_since(root, commit)?;
    let tests: BTreeSet<&str> = pairs.iter().map(|(t, _)| t.rel.as_str()).collect();
    let oids: BTreeSet<&str> = history
        .iter()
        .flat_map(|c| c.iter().filter(|(p, _)| tests.contains(p.as_str())))
        .flat_map(|(_, t)| [t.before.as_deref(), t.after.as_deref()])
        .flatten()
        .collect();
    let bytes: HashMap<String, Vec<u8>> =
        git::blobs(root, &oids.into_iter().collect::<Vec<_>>())?.into_iter().collect();
    let mut out: Vec<Follows> = pairs
        .into_iter()
        .filter_map(|(t, s)| {
            let (commits, followed) = tally(&history, (t.pack, &t.rel), &s.rel, &bytes);
            let row = Follows { test: t.rel.clone(), subject: s.rel.clone(), commits, followed };
            follows_code(commits, followed).then_some(row)
        })
        .collect();
    out.sort_by(|a, b| b.commits.cmp(&a.commits).then_with(|| a.test.cmp(&b.test)));
    Ok(out)
}

#[cfg(test)]
mod tests;
