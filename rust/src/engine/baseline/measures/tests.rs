use std::collections::BTreeMap;

use super::super::merge::merge;
use super::super::{Baseline, Fell, compare, next_entries, parse_baseline, render};
use super::*;
use crate::checks::finding::{Finding, Severity};

const K: &str = "complexity|cyclomatic|a.py|run";

fn found(measures: &[Option<u64>]) -> Vec<Finding> {
    let one = |m: &Option<u64>| Finding {
        measure: *m,
        ..Finding::new("complexity", "cyclomatic", Severity::Medium, "a.py", 1, "run", "m")
    };
    measures.iter().map(one).collect()
}

fn sized(measures: &[u64]) -> Vec<Finding> {
    found(&measures.iter().copied().map(Some).collect::<Vec<_>>())
}

fn mark(e: Option<Entry>) -> Baseline {
    Baseline { entries: e.map(|e| (K.to_owned(), e)).into_iter().collect(), floors: BTreeMap::new() }
}

fn listed(measures: &[u64]) -> Entry {
    Entry::of_measures(measures.to_vec())
}

/// Whether each finding is new against `was`.
fn fresh(was: &Entry, mut findings: Vec<Finding>) -> Vec<bool> {
    compare(&mut findings, Some(&mark(Some(was.clone()))), None);
    findings.iter().map(Finding::is_new).collect()
}

fn next(was: Option<&Entry>, findings: &[Finding], accept_new: bool) -> Option<Entry> {
    next_entries(findings, Some(&mark(was.cloned())), accept_new, None).remove(K)
}

fn fell(was: &Entry, measures: &[u64]) -> Vec<Fell> {
    compare(&mut sized(measures), Some(&mark(Some(was.clone()))), None)
}

// The issue's example.
#[test]
fn a_smaller_one_that_grew_is_new_and_only_that_one() {
    let was = listed(&[17, 41]);
    assert_eq!(was, Entry { n: 2, m: Some(41), ms: vec![41, 17] });
    assert_eq!(fresh(&was, sized(&[41, 39])), [false, true]);
    assert_eq!(fresh(&was, sized(&[42, 17])), [true, false], "the largest too, and only it");
    assert_eq!(fresh(&was, sized(&[17, 41, 17])), [false, false, true], "one more of the same size");
}

#[test]
fn moving_shrinking_or_deleting_one_passes() {
    let was = listed(&[41, 30, 17]);
    for now in [&[41, 30, 17][..], &[17, 41, 30], &[41, 30, 5], &[30, 30, 17], &[1, 1, 1], &[41, 30], &[17], &[30, 17]]
    {
        assert!(!fresh(&was, sized(now)).contains(&true), "{now:?}");
    }
}

#[test]
fn an_entry_without_measures_is_read_as_it_always_was() {
    let was = Entry::flat(2, Some(41));
    assert_eq!(fresh(&was, sized(&[41, 39])), [false, false]);
    assert_eq!(fresh(&was, sized(&[42, 17])), [true, true]);
    assert_eq!(fresh(&was, sized(&[17, 9, 41])), [false, false, true], "the first two in the run");
    assert!(fell(&was, &[41, 17]).is_empty(), "measures it never recorded have not fallen");
}

#[test]
fn findings_of_which_one_has_no_measure_are_held_to_the_count_and_the_largest() {
    let was = listed(&[41, 17]);
    assert_eq!(fresh(&was, found(&[Some(39), None])), [false, false]);
    assert_eq!(fresh(&was, found(&[Some(42), None])), [true, true]);
    // Rewriting then does not forget what was recorded.
    assert_eq!(next(Some(&was), &found(&[Some(39), None]), false), Some(listed(&[39, 17])));
    assert_eq!(next(Some(&was), &found(&[None, None, None]), false), Some(was));
}

#[test]
fn rewriting_takes_the_smaller_at_each_rank_and_leaves_what_grew_red() {
    let was = listed(&[40, 16]);
    assert_eq!(next(Some(&was), &sized(&[40, 38, 16]), false), Some(was.clone()));
    assert_eq!(next(Some(&was), &sized(&[40, 39]), false), Some(was.clone()));
    assert_eq!(next(Some(&was), &sized(&[12, 40]), false), Some(listed(&[40, 12])));
    assert_eq!(next(Some(&was), &sized(&[16]), false), Some(Entry::flat(1, Some(16))));
    let old = Entry::flat(2, Some(41));
    assert_eq!(next(Some(&old), &sized(&[41, 17]), false), Some(listed(&[41, 17])));
    assert_eq!(next(Some(&old), &sized(&[50, 17]), false), Some(listed(&[41, 17])), "capped by `m`");
    assert_eq!(next(Some(&old), &sized(&[41, 41]), false), Some(old), "equal measures are written as before");
}

#[test]
fn accept_new_records_what_is_there_but_for_what_it_refuses() {
    let was = listed(&[40, 16]);
    assert_eq!(next(Some(&was), &sized(&[40, 38, 16]), true), Some(listed(&[40, 38, 16])));
    let refusing = |measures: &[u64], refused: u64| {
        let mut all = sized(measures);
        all.iter_mut().for_each(|f| f.no_accept = f.measure == Some(refused));
        all
    };
    assert_eq!(next(Some(&was), &refusing(&[41, 16], 41), true), Some(was.clone()));
    assert_eq!(next(Some(&was), &refusing(&[41, 60, 16], 41), true), Some(listed(&[60, 40, 16])));
    assert_eq!(next(None, &refusing(&[41, 60], 60), true), Some(Entry::flat(1, Some(41))));
    assert_eq!(next(None, &refusing(&[60], 60), true), None);
}

#[test]
fn a_smaller_measure_at_any_rank_has_fallen_and_says_so() {
    let was = listed(&[41, 17]);
    assert!(fell(&was, &[17, 41]).is_empty());
    assert!(fell(&was, &[41, 39]).is_empty(), "growth is no fall");
    let all = fell(&was, &[41, 12]);
    assert_eq!((all[0].was.ms.as_slice(), all[0].now.ms.as_slice()), (&[41, 17][..], &[41, 12][..]));
    assert_eq!(fell(&was, &[41]).len(), 1);
}

#[test]
fn measures_are_written_on_the_entry_s_line_and_read_back() {
    let b = mark(Some(listed(&[41, 17])));
    let text = render(&b).unwrap();
    assert!(text.contains(&format!("\n    \"{K}\": {{\"n\": 2, \"m\": 41, \"ms\": [41, 17]}}\n")), "{text}");
    assert_eq!(parse_baseline(&text, "b").unwrap(), b);
}

#[test]
fn a_list_that_disagrees_with_its_entry_is_an_error() {
    let read = |e: &str| parse_baseline(&format!(r#"{{"version": 2, "entries": {{"{K}": {e}}}}}"#), "b");
    for (bad, why) in [
        (r#"{"n": 2, "ms": [41, 17]}"#, "without `m`"),
        (r#"{"n": 3, "m": 41, "ms": [41, 17]}"#, "one measure for each"),
        (r#"{"n": 1, "m": 41, "ms": []}"#, "one measure for each"),
        (r#"{"n": 2, "m": 41, "ms": [17, 41]}"#, "largest first"),
        (r#"{"n": 2, "m": 50, "ms": [41, 17]}"#, "whose first is not `m`"),
        (r#"{"n": 2, "m": 41, "ms": [41, 41]}"#, "equal measures"),
        (r#"{"n": 1, "m": 41, "ms": [41]}"#, "equal measures"),
        (r#"{"n": 2, "m": 41, "ms": null}"#, "null"),
        (r#"{"n": 2, "m": 41, "ms": [41, -1]}"#, "-1"),
        (r#"{"n": 2, "m": 41, "ms": [41, 1.5]}"#, "1.5"),
    ] {
        let e = read(bad).unwrap_err().to_string();
        assert!(e.contains(why), "{bad}: {e}");
    }
    assert!(read(r#"{"n": 2, "m": 41, "ms": [41, 17]}"#).is_ok());
    // A count is a number in a file: no list is made of its length.
    let huge = Entry::flat(u32::MAX, Some(9));
    assert_eq!(huge.lower(&huge), huge);
}

/// Numbers that look random and are the same in every run.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % sides
    }

    /// Up to four measures out of six, so that ties and near misses are common.
    fn measures(&mut self) -> Vec<u64> {
        (0..=self.roll(4)).map(|_| 1 + self.roll(6)).collect()
    }

    /// As `measures`, one in eight without.
    fn findings(&mut self) -> Vec<Finding> {
        let all: Vec<_> = self.measures().into_iter().map(|m| (self.roll(8) > 0).then_some(m)).collect();
        found(&all)
    }

    /// An entry as this Tidemark writes it, or as an older one did.
    fn entry(&mut self) -> Entry {
        let e = Entry::of_measures(self.measures());
        if self.roll(3) == 0 { Entry::flat(e.n, e.m) } else { e }
    }

    /// `o` as a branch leaves it: as it was, lowered to its code, accepted anew, gone.
    fn branch(&mut self, o: Option<&Entry>) -> Option<Entry> {
        match self.roll(6) {
            0 => o.cloned(),
            1 => None,
            2 => Some(self.entry()),
            _ => o.map(|o| o.lower(&self.entry())),
        }
    }
}

fn passes(e: Option<&Entry>, findings: &[Finding]) -> bool {
    e.is_some_and(|e| !fresh(e, findings.to_vec()).contains(&true))
}

// What a rewritten entry lets through, the entry before it let through, and so
// does a mark recorded now. And what the mark held stays held.
#[test]
fn a_rewritten_entry_never_passes_what_the_old_one_failed() {
    let mut dice = Dice(180);
    for _ in 0..20_000 {
        let (was, now, then) = (dice.entry(), dice.findings(), dice.findings());
        let wrote = next(Some(&was), &now, false).unwrap();
        let recorded = next_entries(&now, None, false, None).remove(K).unwrap();
        if passes(Some(&wrote), &then) {
            assert!(passes(Some(&was), &then), "{was:?} {now:?} {wrote:?}");
            assert!(passes(Some(&recorded), &then), "{recorded:?} {now:?} {wrote:?}");
        }
        assert_eq!(passes(Some(&was), &now), passes(Some(&wrote), &now), "{was:?} {now:?} {wrote:?}");
        assert!(!wrote.fell_to(&recorded), "strict mode passes after one rewrite: {was:?} {now:?} {wrote:?}");
        assert_eq!(parse_baseline(&render(&mark(Some(wrote.clone()))).unwrap(), "b").unwrap(), mark(Some(wrote)));
    }
}

#[test]
fn accept_new_passes_all_it_may_and_nothing_it_refuses() {
    let mut dice = Dice(19);
    for _ in 0..20_000 {
        let (was, mut now) = (dice.entry(), dice.findings());
        assert!(passes(next(Some(&was), &now, true).as_ref(), &now), "{was:?} {now:?}");
        // One without a measure is judged with the others by the count alone.
        now.retain(|f| f.measure.is_some());
        now.iter_mut().for_each(|f| f.no_accept = dice.roll(2) == 0);
        let refused: Vec<Finding> = now.iter().filter(|f| f.no_accept).cloned().collect();
        let wrote = next(Some(&was), &now, true);
        assert!(refused.is_empty() || passes(Some(&was), &refused) || !passes(wrote.as_ref(), &now), "{was:?} {now:?}");
    }
}

#[test]
fn an_entry_moved_on_both_branches_never_merges_to_one_weaker_than_either() {
    let mut dice = Dice(90);
    let mut merged = 0;
    for _ in 0..40_000 {
        let o = (dice.roll(5) > 0).then(|| dice.entry());
        let (a, b, then) = (dice.branch(o.as_ref()), dice.branch(o.as_ref()), dice.findings());
        let m = merge(&mark(o.clone()), &mark(a.clone()), &mark(b.clone()));
        // Moved on one side alone, it is that side's decision.
        if a == o || b == o || m.conflicts() > 0 {
            continue;
        }
        merged += 1;
        let kept = m.baseline.entries.get(K);
        assert!(!passes(kept, &then) || (passes(a.as_ref(), &then) && passes(b.as_ref(), &then)), "{o:?} {a:?} {b:?}");
    }
    assert!(merged > 1_000, "the branches must often merge: {merged}");
}
