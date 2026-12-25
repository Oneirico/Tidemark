//! Which file that is gone a new file is (#176): the same content under another
//! path, or nearly the same. Pure: the caller hands over the bytes, the old
//! ones from git's objects, and decides what "gone" and "new" mean — a file
//! that still exists is never a source, so a copy is never a rename.
//!
//! One file moves to one file, the most alike first. Too strict and a person
//! records the debt again by hand; too loose and the debt of a deleted file
//! pays for another one's, so the doubt goes to "not a rename". What follows
//! from a match is only a cap (`baseline::moves`): the mark never rises.
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

/// A file and the path it has now.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Rename {
    pub from: String,
    pub to: String,
}

/// How alike two files must be: shared lines over the larger file's, by length.
/// Measured (#176) on 502 published crates, each file against the closest
/// other file beside it, and on this repository's 16 renames. At 75 %, 1.7 % of
/// the files of 50 lines and more have an unrelated look-alike (3.9 % at 60 %),
/// and 13 of the 16 renames are seen; a file split in half shares half.
const ALIKE_PERCENT: usize = 75;

/// Below this many lines that say something, only identical content counts:
/// in the same measurement a file of 5 to 19 lines had a look-alike at 75 %
/// two to three times as often as one of 20 to 49, sharing only its boilerplate.
const MIN_LINES: usize = 20;

/// By path, a file's bytes.
pub type Contents = BTreeMap<String, Vec<u8>>;

/// The renames among `gone` (files that exist no more, as they were) and
/// `fresh` (files that did not exist then, as they are), sorted.
pub fn pair(gone: &Contents, fresh: &Contents) -> Vec<Rename> {
    let mut out: BTreeMap<&str, &str> = BTreeMap::new();
    let mut taken = BTreeSet::new();
    take(identical(gone, fresh), &mut out, &mut taken);
    let from = texts(gone, |p| !out.contains_key(p));
    let to = texts(fresh, |p| !taken.contains(p));
    take(alike(&from, &to), &mut out, &mut taken);
    out.into_iter().map(|(from, to)| Rename { from: from.to_owned(), to: to.to_owned() }).collect()
}

/// The best of `found` whose two files are both still free, then the next.
fn take<'a>(mut found: Vec<Match<'a>>, out: &mut BTreeMap<&'a str, &'a str>, taken: &mut BTreeSet<&'a str>) {
    found.sort_unstable();
    for Match { from, to, .. } in found {
        if !out.contains_key(from) && taken.insert(to) {
            out.insert(from, to);
        }
    }
}

/// A pair that may be a rename. Sorts best first: most alike, then the longest
/// common end of the path (`lib/a/x.py` is `src/a/x.py` before it is
/// `src/b/x.py`), then by path, so that a run always answers the same.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Match<'a> {
    unlike: Reverse<usize>,
    kin: Reverse<usize>,
    from: &'a str,
    to: &'a str,
}

fn matched<'a>(score: usize, from: &'a str, to: &'a str) -> Match<'a> {
    let kin = from.rsplit('/').zip(to.rsplit('/')).take_while(|(a, b)| a == b).count();
    Match { unlike: Reverse(score), kin: Reverse(kin), from, to }
}

/// Every pair with the same bytes.
fn identical<'a>(gone: &'a Contents, fresh: &'a Contents) -> Vec<Match<'a>> {
    let mut by_bytes: BTreeMap<&[u8], Vec<&str>> = BTreeMap::new();
    for (path, bytes) in fresh {
        by_bytes.entry(bytes).or_default().push(path);
    }
    let same = |bytes: &Vec<u8>| by_bytes.get(bytes.as_slice()).into_iter().flatten().copied();
    gone.iter().flat_map(|(from, bytes)| same(bytes).map(move |to| matched(0, from, to))).collect()
}

/// A file as its lines that say something: trimmed, sorted, with their length.
struct Text<'a> {
    path: &'a str,
    lines: Vec<&'a [u8]>,
    weight: usize,
}

/// The files still free that are long enough to be compared.
fn texts<'a>(all: &'a Contents, free: impl Fn(&str) -> bool) -> Vec<Text<'a>> {
    let read = all.iter().filter(|(p, _)| free(p)).map(|(p, bytes)| text(p, bytes));
    read.filter(|t| t.lines.len() >= MIN_LINES).collect()
}

/// A line of brackets or blanks is in every file and is no evidence; nor is
/// indentation or a line ending, which a formatter changes on its own.
fn text<'a>(path: &'a str, bytes: &'a [u8]) -> Text<'a> {
    let says = |l: &&[u8]| l.iter().any(|b| b.is_ascii_alphanumeric() || !b.is_ascii());
    let mut lines: Vec<&[u8]> = bytes.split(|&b| b == b'\n').map(<[u8]>::trim_ascii).filter(says).collect();
    lines.sort_unstable();
    let weight = lines.iter().map(|l| l.len()).sum();
    Text { path, lines, weight }
}

/// Every pair at or past `ALIKE_PERCENT`.
fn alike<'a>(gone: &[Text<'a>], fresh: &[Text<'a>]) -> Vec<Match<'a>> {
    let mut out = Vec::new();
    for a in gone {
        for b in fresh {
            let most = a.weight.max(b.weight).max(1);
            // The smaller file is all it could share: most pairs end here.
            if enough(a.weight.min(b.weight), most) {
                let shared = shared(&a.lines, &b.lines);
                if enough(shared, most) {
                    // Ten thousandths, so that 91 % goes before 90.
                    out.push(matched(shared.saturating_mul(10_000) / most, a.path, b.path));
                }
            }
        }
    }
    out
}

fn enough(shared: usize, most: usize) -> bool {
    shared.saturating_mul(100) >= most.saturating_mul(ALIKE_PERCENT)
}

/// The length of the lines both hold, each as often as both hold it.
fn shared(a: &[&[u8]], b: &[&[u8]]) -> usize {
    let (mut a, mut b) = (a.iter().peekable(), b.iter().peekable());
    let mut sum = 0usize;
    while let (Some(x), Some(y)) = (a.peek(), b.peek()) {
        match x.cmp(y) {
            std::cmp::Ordering::Less => drop(a.next()),
            std::cmp::Ordering::Greater => drop(b.next()),
            std::cmp::Ordering::Equal => {
                sum = sum.saturating_add(x.len());
                a.next();
                b.next();
            }
        }
    }
    sum
}

#[cfg(test)]
mod tests;
