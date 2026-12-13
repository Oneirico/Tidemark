//! Word shingles: how much of one text another holds (`docs/research/agent-slop.md`
//! §5). A shingle is a run of `WIDTH` words, lower-cased, punctuation dropped;
//! a text is the set of its shingles, hashed. Containment, not Jaccard: the
//! share of the *smaller* text's shingles the other holds, so a short document
//! restated inside a long one shows up.
//!
//! `Index` finds the overlapping pairs without comparing every pair: it walks
//! each shingle's texts, and a shingle that many texts share is boilerplate
//! and skipped, which also bounds the work per shingle.
use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::{Hash, Hasher};

/// Words per shingle: long enough that a shared one is a copied phrase, not a
/// common one (eight, as measured).
pub const WIDTH: usize = 8;

/// A shingle in at least this many texts is boilerplate (a licence line, a
/// template's heading), not one text restating another.
pub const COMMON: usize = 30;

pub type Shingles = HashSet<u64>;

/// The words of `text`: runs of letters and digits, lower-cased.
pub fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect()
}

/// Every `WIDTH`-word run of `words`, hashed. Fewer words than `WIDTH`: none.
pub fn shingles(words: &[String]) -> Shingles {
    words
        .windows(WIDTH)
        .map(|run| {
            // The hasher's keys are fixed, so a hash is the same on every thread
            // of a run; a hash never leaves the run.
            let mut h = DefaultHasher::new();
            run.hash(&mut h);
            h.finish()
        })
        .collect()
}

/// `shared` over the smaller of two sizes; 0 when either is empty.
pub fn containment(shared: usize, a: usize, b: usize) -> f64 {
    let smaller = a.min(b);
    if smaller == 0 { 0.0 } else { shared as f64 / smaller as f64 }
}

/// 64 bits of FNV-1a over `bytes`: stable across builds and platforms, as
/// std's hasher is not, so it may stand in a key a baseline keeps.
pub fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3))
}

/// Which texts hold each shingle.
#[derive(Default)]
pub struct Index {
    holders: HashMap<u64, Vec<usize>>,
}

impl Index {
    /// Each of `sets` as text `0..sets.len()`.
    pub fn new(sets: &[Shingles]) -> Index {
        let mut holders: HashMap<u64, Vec<usize>> = HashMap::new();
        for (i, set) in sets.iter().enumerate() {
            for h in set {
                holders.entry(*h).or_default().push(i);
            }
        }
        Index { holders }
    }

    /// Per pair of texts `(a, b)`, `a < b`, the shingles they share, leaving
    /// out each shingle in `COMMON` texts or more.
    pub fn pairs(&self) -> BTreeMap<(usize, usize), usize> {
        let mut out = BTreeMap::new();
        for texts in self.holders.values().filter(|t| t.len() > 1 && t.len() < COMMON) {
            for (i, a) in texts.iter().enumerate() {
                for b in texts.iter().skip(i + 1) {
                    *out.entry(((*a).min(*b), (*a).max(*b))).or_insert(0) += 1;
                }
            }
        }
        out
    }

    /// The shingles of the index that `set` also holds, per text: how much of
    /// `set` each text holds.
    pub fn shared_with(&self, set: &Shingles) -> BTreeMap<usize, usize> {
        let mut out = BTreeMap::new();
        for texts in set.iter().filter_map(|h| self.holders.get(h)) {
            for t in texts {
                *out.entry(*t).or_insert(0) += 1;
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(text: &str) -> Shingles {
        shingles(&words(text))
    }

    #[test]
    fn a_shingle_is_eight_words_whatever_the_case_and_punctuation() {
        assert_eq!(set("One two three four five six seven."), Shingles::new());
        assert_eq!(set("one two three four five six seven eight").len(), 1);
        assert_eq!(set("One, two — three four five six: seven EIGHT"), set("one two three four five six seven eight"));
        assert_eq!(set("a b c d e f g h i").len(), 2);
    }

    #[test]
    fn the_index_counts_what_pairs_share_and_skips_what_is_common() {
        let texts =
            ["the quick brown fox jumps over the lazy dog today", "a quick brown fox jumps over the lazy dog today"];
        let mut sets: Vec<Shingles> = texts.iter().map(|t| set(t)).collect();
        sets.push(set("nothing in common with either of those two texts at all"));
        let pairs = Index::new(&sets).pairs();
        assert_eq!(pairs, BTreeMap::from([((0, 1), 2)]));
        assert_eq!(containment(2, sets[0].len(), sets[1].len()), 2.0 / 3.0);
        // The same phrase in COMMON texts is boilerplate: no pair.
        let many: Vec<Shingles> = (0..COMMON).map(|_| set(texts[0])).collect();
        assert!(Index::new(&many).pairs().is_empty());
        let fewer: Vec<Shingles> = (0..COMMON - 1).map(|_| set(texts[0])).collect();
        assert_eq!(Index::new(&fewer).pairs().len(), (COMMON - 1) * (COMMON - 2) / 2);
        assert_eq!(Index::new(&sets).shared_with(&set(texts[1])), BTreeMap::from([(0, 2), (1, 3)]));
    }
}
