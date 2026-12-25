use super::*;

fn baseline(entries: &[(&str, u32, Option<u64>)], floors: &[(&str, u64)]) -> Baseline {
    Baseline {
        entries: entries.iter().map(|(k, n, m)| ((*k).to_owned(), Entry::flat(*n, *m))).collect(),
        floors: floors.iter().map(|(k, v)| ((*k).to_owned(), *v)).collect(),
    }
}

#[test]
fn a_raise_an_addition_a_fall_and_a_removal_are_each_counted() {
    let was = baseline(
        &[("size|lines|a.py|a.py", 1, Some(420)), ("c|r|b.py|k", 3, None), ("c|r|c.py|k", 2, None)],
        &[("tests|t.py|count", 5)],
    );
    let now = baseline(
        &[("size|lines|a.py|a.py", 1, Some(450)), ("c|r|b.py|k", 1, None), ("c|r|new.py|k", 4, None)],
        &[("tests|t.py|count", 3)],
    );
    let s = since(&was, &now, 10);
    assert_eq!((s.added, s.raised, s.lowered, s.removed, s.floors_lowered), (1, 1, 1, 1, 1));
    let keys: Vec<&str> = s.accepted.iter().map(|a| a.key.as_str()).collect();
    // The new key's rise (4) is larger than the measure's (count 0).
    assert_eq!(keys, ["c|r|new.py|k", "size|lines|a.py|a.py"]);
    assert_eq!(s.accepted[1].before, Some(Count { n: 1, m: Some(420), ms: vec![] }));
    assert_eq!(since(&was, &now, 1).accepted.len(), 1);
}

#[test]
fn the_nearest_false_positive_an_unchanged_baseline_accepts_nothing() {
    let b = baseline(&[("c|r|a.py|k", 2, Some(7))], &[("tests|t.py|count", 5)]);
    let s = since(&b, &b, 10);
    assert_eq!((s.added, s.raised, s.lowered, s.removed, s.floors_lowered), (0, 0, 0, 0, 0));
    assert!(s.accepted.is_empty());
    // A floor that rose is the ratchet working, not debt accepted.
    let up = baseline(&[("c|r|a.py|k", 2, Some(7))], &[("tests|t.py|count", 9)]);
    assert_eq!(since(&b, &up, 10).floors_lowered, 0);
}

#[test]
fn a_smaller_measure_that_rose_or_fell_counts_and_listing_them_does_not() {
    let of = |e: Entry| Baseline { entries: BTreeMap::from([("c|r|a.py|run".to_owned(), e)]), ..Baseline::default() };
    let listed = |ms: &[u64]| of(Entry::of_measures(ms.to_vec()));
    let moved = |was: &Baseline, now: &Baseline| {
        let s = since(was, now, 10);
        (s.raised, s.lowered)
    };
    assert_eq!(moved(&listed(&[41, 17]), &listed(&[41, 39])), (1, 0));
    assert_eq!(moved(&listed(&[41, 17]), &listed(&[41, 12])), (0, 1));
    assert_eq!(moved(&of(Entry::flat(2, Some(41))), &listed(&[41, 17])), (0, 0), "rewritten by a newer Tidemark");
    let raised = since(&listed(&[41, 17]), &listed(&[41, 39]), 10).accepted;
    assert_eq!(
        serde_json::to_value(&raised).unwrap(),
        serde_json::json!([{ "key": "c|r|a.py|run", "before": { "n": 2, "m": 41, "ms": [41, 17] },
            "after": { "n": 2, "m": 41, "ms": [41, 39] } }])
    );
}

#[test]
fn an_accepted_entry_is_written_with_null_before_when_new() {
    let s = since(&baseline(&[], &[]), &baseline(&[("c|r|a.py|k", 2, None)], &[]), 10);
    let json = serde_json::to_value(&s.accepted).unwrap();
    assert_eq!(json, serde_json::json!([{ "key": "c|r|a.py|k", "before": null, "after": { "n": 2 } }]));
}
