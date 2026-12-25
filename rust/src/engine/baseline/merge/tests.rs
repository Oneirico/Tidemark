use super::*;
use crate::engine::baseline::parse_baseline;

const K: &str = "size|file|a.py|file";

fn e(n: u32) -> Entry {
    Entry::flat(n, None)
}

fn em(n: u32, m: u64) -> Entry {
    Entry::flat(n, Some(m))
}

fn with(entries: &[(&str, Entry)], floors: &[(&str, u64)]) -> Baseline {
    Baseline {
        entries: entries.iter().map(|(k, e)| ((*k).to_owned(), e.clone())).collect(),
        floors: floors.iter().map(|(k, f)| ((*k).to_owned(), *f)).collect(),
    }
}

fn one(e: Option<Entry>) -> Baseline {
    with(&e.map(|e| vec![(K, e)]).unwrap_or_default(), &[])
}

/// The merge of one key's three versions: Some(value) clean, None a conflict.
fn key(o: Option<Entry>, a: Option<Entry>, b: Option<Entry>) -> Option<Option<Entry>> {
    let m = merge(&one(o), &one(a), &one(b));
    if m.entry_conflicts.is_empty() { Some(m.baseline.entries.get(K).cloned()) } else { None }
}

/// Every hunk resolved to one side: what a person choosing it would commit.
fn resolve(text: &str, ours: bool) -> String {
    let mut out = String::new();
    let mut keep = true;
    for line in text.lines() {
        match line {
            "<<<<<<< ours" => keep = ours,
            "=======" => keep = !ours,
            ">>>>>>> theirs" => keep = true,
            l if keep => {
                out.push_str(l);
                out.push('\n');
            }
            _ => {}
        }
    }
    out
}

#[test]
fn a_key_changed_on_one_side_only_takes_that_side() {
    assert_eq!(key(Some(e(3)), Some(e(2)), Some(e(3))), Some(Some(e(2))));
    assert_eq!(key(Some(e(3)), Some(e(3)), Some(e(2))), Some(Some(e(2))));
    // An `--accept-new` raise on one side is that side's reviewed decision.
    assert_eq!(key(Some(e(3)), Some(e(5)), Some(e(3))), Some(Some(e(5))));
}

#[test]
fn a_key_lowered_on_both_takes_the_lower() {
    assert_eq!(key(Some(e(5)), Some(e(4)), Some(e(2))), Some(Some(e(2))));
    assert_eq!(key(Some(em(2, 900)), Some(em(2, 700)), Some(em(1, 800))), Some(Some(em(1, 700))));
    let m = merge(&one(Some(e(5))), &one(Some(e(4))), &one(Some(e(2))));
    assert_eq!(m.lowered_on_both, 1);
}

/// One finding per measure, listed when they differ (#180).
fn ms(all: &[u64]) -> Option<Entry> {
    Some(Entry::of_measures(all.to_vec()))
}

#[test]
fn listed_measures_lowered_on_both_take_the_smaller_at_each_rank() {
    assert_eq!(key(ms(&[41, 17]), ms(&[41, 12]), ms(&[35, 17])), Some(ms(&[35, 12])));
    assert_eq!(key(ms(&[41, 30, 17]), ms(&[30, 17]), ms(&[41, 29, 17])), Some(ms(&[30, 17])));
    assert_eq!(key(ms(&[41, 17]), None, ms(&[41, 12])), Some(None));
    let m = merge(&one(ms(&[41, 17])), &one(ms(&[41, 12])), &one(ms(&[35, 17])));
    assert_eq!(m.lowered_on_both, 1);
}

#[test]
fn a_smaller_measure_raised_on_one_side_conflicts_with_a_lowering_on_the_other() {
    assert_eq!(key(ms(&[41, 17]), ms(&[41, 39]), ms(&[35, 17])), None);
    assert_eq!(key(ms(&[41, 17]), Some(em(2, 41)), ms(&[35, 17])), None, "raised to two of 41");
    assert_eq!(key(ms(&[41, 17]), Some(em(2, 41)), ms(&[41, 39])), None, "both raised");
    assert_eq!(key(ms(&[41, 17]), ms(&[41, 39]), ms(&[41, 17])), Some(ms(&[41, 39])), "one side's decision");
}

// One branch ran the newer Tidemark's `baseline`, the other an older one's.
#[test]
fn an_entry_rewritten_with_its_measures_merges_with_one_without_to_the_tighter() {
    let old = |n, m| Some(em(n, m));
    assert_eq!(key(old(2, 41), ms(&[41, 17]), old(2, 41)), Some(ms(&[41, 17])));
    assert_eq!(key(old(3, 41), ms(&[41, 17, 9]), old(2, 30)), Some(ms(&[30, 17])));
    assert_eq!(key(old(2, 41), ms(&[41, 17]), None), Some(None));
    // The same `--accept-new`, recorded by each version in its own way.
    assert_eq!(key(old(2, 30), old(2, 41), ms(&[41, 17])), Some(ms(&[41, 17])));
    assert_eq!(key(None, ms(&[41, 17]), old(2, 41)), Some(ms(&[41, 17])));
    // Not the same: a raise the rewritten side did not take.
    assert_eq!(key(old(2, 41), ms(&[41, 17]), old(2, 50)), None);
}

#[test]
fn a_key_removed_on_one_side_and_unchanged_or_lowered_on_the_other_is_removed() {
    assert_eq!(key(Some(e(3)), None, Some(e(3))), Some(None));
    assert_eq!(key(Some(e(3)), Some(e(3)), None), Some(None));
    assert_eq!(key(Some(e(3)), None, Some(e(1))), Some(None));
    assert_eq!(key(Some(e(3)), None, None), Some(None));
}

#[test]
fn a_key_added_on_one_side_is_kept() {
    assert_eq!(key(None, Some(e(1)), None), Some(Some(e(1))));
    assert_eq!(key(None, None, Some(em(1, 450))), Some(Some(em(1, 450))));
    // The same addition on both sides is one decision, not two.
    assert_eq!(key(None, Some(e(2)), Some(e(2))), Some(Some(e(2))));
}

// The issue's nearest false positive: two `--accept-new`s to different values.
#[test]
fn a_key_raised_on_both_to_different_values_conflicts() {
    assert_eq!(key(Some(e(3)), Some(e(4)), Some(e(5))), None);
    assert_eq!(key(None, Some(e(1)), Some(e(2))), None);
    assert_eq!(key(Some(em(1, 400)), Some(em(1, 450)), Some(em(1, 420))), None);
}

#[test]
fn a_key_raised_on_one_side_and_lowered_on_the_other_conflicts() {
    assert_eq!(key(Some(e(3)), Some(e(5)), Some(e(2))), None);
    assert_eq!(key(Some(e(3)), Some(e(5)), None), None);
    // Fewer findings but a larger measure is a raise too.
    assert_eq!(key(Some(em(2, 500)), Some(em(1, 600)), Some(em(2, 400))), None);
}

#[test]
fn floors_take_one_sides_move_or_the_higher_of_two_raises() {
    let f = |o: Option<u64>, a: Option<u64>, b: Option<u64>| {
        let b_ = |v: Option<u64>| with(&[], &v.map(|v| vec![("tests|t.py|tests", v)]).unwrap_or_default());
        let m = merge(&b_(o), &b_(a), &b_(b));
        if m.floor_conflicts.is_empty() { Some(m.baseline.floors.get("tests|t.py|tests").copied()) } else { None }
    };
    assert_eq!(f(Some(4), Some(6), Some(4)), Some(Some(6)));
    assert_eq!(f(Some(4), Some(6), Some(9)), Some(Some(9)));
    assert_eq!(f(None, Some(3), Some(5)), Some(Some(5)));
    // A floor lowered (`--accept-new`) on one side only is that side's decision.
    assert_eq!(f(Some(4), Some(2), Some(4)), Some(Some(2)));
    assert_eq!(f(Some(4), None, Some(4)), Some(None));
    // Lowered on one side and raised, or lowered differently, on the other: a conflict.
    assert_eq!(f(Some(4), Some(2), Some(6)), None);
    assert_eq!(f(Some(4), Some(2), Some(3)), None);
    assert_eq!(f(Some(4), None, Some(6)), None);
}

#[test]
fn the_conflicted_file_marks_only_the_conflict_and_each_side_reads() {
    let base = with(&[("a|r|x|k", e(1)), ("b|r|x|k", e(3)), ("c|r|x|k", e(2))], &[("t|x|n", 4)]);
    let ours = with(&[("a|r|x|k", e(1)), ("b|r|x|k", e(4)), ("c|r|x|k", e(1))], &[("t|x|n", 4)]);
    let theirs = with(&[("a|r|x|k", e(1)), ("b|r|x|k", e(5)), ("c|r|x|k", e(2))], &[("t|x|n", 4)]);
    let m = merge(&base, &ours, &theirs);
    assert_eq!(m.conflicts(), 1);
    let text = conflicted(&m).unwrap();
    assert_eq!(text.matches("<<<<<<< ours").count(), 1);
    assert!(text.contains(
        "<<<<<<< ours\n    \"b|r|x|k\": {\"n\": 4},\n=======\n    \"b|r|x|k\": {\"n\": 5},\n>>>>>>> theirs\n"
    ));
    let as_ours = parse_baseline(&resolve(&text, true), "ours").unwrap();
    let as_theirs = parse_baseline(&resolve(&text, false), "theirs").unwrap();
    assert_eq!(as_ours.entries.get("b|r|x|k"), Some(&e(4)));
    assert_eq!(as_theirs.entries.get("b|r|x|k"), Some(&e(5)));
    // The clean merge of the rest stands on both sides.
    assert_eq!(as_ours.entries.get("c|r|x|k"), Some(&e(1)));
    assert_eq!(as_theirs.floors.get("t|x|n"), Some(&4));
}

#[test]
fn a_conflict_in_the_last_member_keeps_both_sides_valid_json() {
    // Ours raises the last key, theirs removes it: the comma of the line
    // before differs, so it joins the hunk.
    let base = with(&[("a|r|x|k", e(1)), ("z|r|x|k", e(2))], &[]);
    let ours = with(&[("a|r|x|k", e(1)), ("z|r|x|k", e(3))], &[]);
    let theirs = with(&[("a|r|x|k", e(1))], &[]);
    let text = conflicted(&merge(&base, &ours, &theirs)).unwrap();
    assert_eq!(parse_baseline(&resolve(&text, true), "ours").unwrap(), ours);
    assert_eq!(parse_baseline(&resolve(&text, false), "theirs").unwrap(), theirs);
}
