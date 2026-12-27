//! What an entry allows, measure by measure (#180). Several findings may share
//! a key — two methods of one name, every function without one — and one
//! largest measure for them all let the smaller grow up to it unseen. So an
//! entry whose findings measure differently holds each measure, largest first.
//!
//! Everything here is by RANK: the largest against the largest, the second
//! against the second. A set of findings passes an entry when it has no more
//! of them and none is above its rank's measure, so the smaller of two entries
//! at each rank passes exactly what both pass: never weaker than either.
use super::{Baseline, Entry};

impl Entry {
    /// `n` findings held to one largest measure, or to none.
    pub fn flat(n: u32, m: Option<u64>) -> Entry {
        Entry { n, m, ms: Vec::new() }
    }

    /// One finding per measure. Equal ones are written as they always were,
    /// so only the entries that need `ms` have it.
    pub fn of_measures(mut ms: Vec<u64>) -> Entry {
        ms.sort_unstable_by(|a, b| b.cmp(a));
        let m = ms.first().copied();
        let n = u32::try_from(ms.len()).unwrap_or(u32::MAX);
        if ms.last().copied() == m {
            ms.clear();
        }
        Entry { n, m, ms }
    }

    /// What is wrong with `ms`, in a file's entry; None when it says what
    /// `of_measures` would. A list that disagrees with its count or its largest
    /// has two readings, and one of them passes debt the other fails.
    pub(super) fn malformed(&self) -> Option<&'static str> {
        if self.m.is_none() {
            return Some("`ms` without `m`");
        }
        if self.ms.len() != self.n as usize {
            return Some("`ms` without one measure for each of its `n` findings");
        }
        if !self.ms.is_sorted_by(|a, b| a >= b) {
            return Some("`ms` that is not sorted, largest first");
        }
        if self.ms.first().copied() != self.m {
            return Some("`ms` whose first is not `m`, the largest");
        }
        (self.ms.first() == self.ms.last()).then_some("`ms` of equal measures, which `n` and `m` alone say")
    }

    /// The measure a finding of this rank is held to. Without `ms`, the largest.
    fn cap(&self, rank: usize) -> Option<u64> {
        self.ms.get(rank).copied().or(self.m)
    }

    /// Both entries' measures at each rank both have. One rank speaks for all
    /// when neither lists them: `n` is a number in a file, not a length.
    fn ranks<'a>(&'a self, other: &'a Entry) -> impl Iterator<Item = (Option<u64>, Option<u64>)> + 'a {
        let listed = self.ms.len().max(other.ms.len()).max(1);
        (0..listed.min(self.n.min(other.n) as usize)).map(|i| (self.cap(i), other.cap(i)))
    }

    /// The tighter of two: the fewer findings, the smaller measure at each rank.
    pub(super) fn lower(&self, other: &Entry) -> Entry {
        if self.ms.is_empty() && other.ms.is_empty() {
            return Entry::flat(self.n.min(other.n), min_defined(self.m, other.m));
        }
        Entry::of_measures(self.ranks(other).filter_map(|(a, b)| min_defined(a, b)).collect())
    }

    /// Both together: room for the findings of each.
    pub(super) fn and(&self, other: &Entry) -> Entry {
        if self.m.is_none() || other.m.is_none() {
            return Entry::flat(self.n.saturating_add(other.n), self.m.max(other.m));
        }
        let caps = |e: &Entry| (0..e.n as usize).filter_map(|i| e.cap(i)).collect::<Vec<_>>();
        Entry::of_measures([caps(self), caps(other)].concat())
    }

    /// Whether `now` holds fewer findings, or measures less at some rank. An
    /// entry without `ms` is judged by its largest alone: the measures it never
    /// recorded have not fallen.
    pub fn fell_to(&self, now: &Entry) -> bool {
        let known = self.ms.len().max(1);
        now.n < self.n || self.ranks(now).take(known).any(|r| matches!(r, (Some(was), Some(now)) if now < was))
    }

    /// Whether `now` holds more findings, or measures more at some rank.
    pub fn rose_to(&self, now: &Entry) -> bool {
        now.n > self.n || self.ranks(now).any(|(was, now)| now > was)
    }

    /// Whether the two differ only in that one of them lists its measures.
    pub(super) fn alike_but_for_measures(&self, other: &Entry) -> bool {
        self.n == other.n && self.m == other.m && self.ms.is_empty() != other.ms.is_empty()
    }
}

impl Baseline {
    /// Whether an entry lists its measures: the file has been switched to them.
    pub fn lists_measures(&self) -> bool {
        self.entries.values().any(|e| !e.ms.is_empty())
    }

    /// Without the lists, as v0.10.0 and older write the file, and how many
    /// entries had one. Those versions refuse a file with a list, so none is
    /// written unasked: it would stop every CI whose pin has not moved (#227).
    pub fn without_measures(mut self) -> (Baseline, usize) {
        let listed = self.entries.values_mut().filter(|e| !e.ms.is_empty());
        let n = listed.map(|e| e.ms.clear()).count();
        (self, n)
    }
}

/// Which findings the measures `caps`, largest first, have room for: the
/// largest finding takes the largest measure if that is no smaller, else it is
/// left without one and the next is tried. In the order of `measures`.
pub(super) fn within(caps: &[u64], measures: &[u64]) -> Vec<bool> {
    let mut largest_first: Vec<(usize, u64)> = measures.iter().copied().enumerate().collect();
    // Stable, so of two alike the first in the run is the one inherited.
    largest_first.sort_by_key(|(_, measure)| std::cmp::Reverse(*measure));
    let mut free = caps.iter().peekable();
    let mut held = vec![false; measures.len()];
    for (i, measure) in largest_first {
        if let Some(h) = held.get_mut(i) {
            *h = free.next_if(|cap| **cap >= measure).is_some();
        }
    }
    held
}

fn min_defined(a: Option<u64>, b: Option<u64>) -> Option<u64> {
    a.zip(b).map(|(a, b)| a.min(b)).or(a).or(b)
}

#[cfg(test)]
mod tests;
