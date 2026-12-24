//! Pairs as a person is shown them: files that all change with one another
//! are one row, not a row for every two of them.
use std::collections::{BTreeSet, HashMap, HashSet};

use super::Pair;

/// Two files or more, every two of which are a pair of one kind.
pub(super) struct Row<'c> {
    /// The strongest pair in it, which it was built from.
    pub first: &'c Pair,
    /// `first`'s two, then the rest in the order they were added.
    pub files: Vec<&'c str>,
    /// The fewest commits any two share.
    pub commits: u32,
    /// The lowest share in any of its pairs.
    pub share: f64,
    /// The files between, where the pairs are indirect.
    pub through: BTreeSet<&'c str>,
}

fn names(p: &Pair) -> (&str, &str) {
    let [a, b] = &p.files;
    (&a.file, &b.file)
}

/// The rows of `pairs`, which come strongest first. Greedy: the strongest
/// pair that is in no row yet starts one, which takes in each file that is a
/// pair with every file already there, the first file's strongest partner
/// first. Files joined only by a chain of pairs stay apart. A pair may be in
/// two rows, so that two groups that overlap are two rows and not many.
///
/// The cost grows with the pairs, not their square: a commit counted holds at
/// most `max_files` files and a pair takes a share of each file's commits, so
/// a file has fewer than `max_files / min_share` partners.
pub(super) fn rows<'c>(pairs: &[&'c Pair]) -> Vec<Row<'c>> {
    let mut partners: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut by_names: HashMap<(&str, &str), &'c Pair> = HashMap::new();
    for p in pairs {
        let (a, b) = names(p);
        partners.entry(a).or_default().push(b);
        partners.entry(b).or_default().push(a);
        by_names.insert((a, b), p);
    }
    let pair_of = |a: &str, b: &str| by_names.get(&(a, b)).or_else(|| by_names.get(&(b, a))).copied();
    let mut shown: HashSet<(&str, &str)> = HashSet::new();
    let mut out = Vec::new();
    for first in pairs {
        let (a, b) = names(first);
        if shown.contains(&(a, b)) {
            continue;
        }
        let mut files = vec![a, b];
        let mut inside: Vec<&'c Pair> = vec![first];
        for file in partners.get(a).into_iter().flatten().filter(|f| **f != b) {
            let with: Option<Vec<&'c Pair>> = files.iter().map(|f| pair_of(f, file)).collect();
            if let Some(with) = with {
                files.push(file);
                inside.extend(with);
            }
        }
        shown.extend(inside.iter().map(|p| names(p)));
        out.push(Row {
            first,
            files,
            commits: inside.iter().map(|p| p.commits).min().unwrap_or(first.commits),
            share: inside.iter().flat_map(|p| &p.files).map(|f| f.share).fold(1.0, f64::min),
            through: inside.iter().filter_map(|p| p.through.as_deref()).collect(),
        });
    }
    out
}

#[cfg(test)]
mod tests;
