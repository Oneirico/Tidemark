use super::*;
use crate::git::Touch;

/// A commit that edited each of `paths`.
fn commit(paths: &[&str]) -> Commit {
    let touch = |i: usize| Touch { before: Some(format!("a{i}")), after: Some(format!("b{i}")) };
    paths.iter().enumerate().map(|(i, p)| ((*p).to_owned(), touch(i))).collect()
}

fn times(n: usize, paths: &[&str]) -> Vec<Commit> {
    vec![commit(paths); n]
}

/// Every pair counted, as `a+b both/each/each`.
fn pairs(history: &[Commit]) -> Vec<String> {
    let row = |t: &Together| format!("{}+{} {}/{}/{}", t.files[0], t.files[1], t.both, t.each[0], t.each[1]);
    count(history, &|_| true).pairs.iter().map(row).collect()
}

#[test]
fn four_commits_together_are_a_pair_and_three_are_not() {
    assert_eq!(pairs(&times(4, &["a.ts", "b.ts"])), ["a.ts+b.ts 4/4/4"]);
    assert!(pairs(&times(3, &["a.ts", "b.ts"])).is_empty());
}

#[test]
fn half_of_each_files_commits_is_a_pair_and_a_file_that_always_changes_is_not() {
    let half = [times(4, &["a.ts", "b.ts"]), times(4, &["a.ts"])].concat();
    assert_eq!(pairs(&half), ["a.ts+b.ts 4/8/4"]);
    // All of b's commits, but under half of a's: a changes with everything.
    let hub = [half, times(1, &["a.ts"])].concat();
    assert!(pairs(&hub).is_empty());
}

#[test]
fn a_commit_of_fifty_paths_counts_and_a_sweep_of_fifty_one_does_not() {
    let names: Vec<String> = (0..49).map(|i| format!("z{i:02}.ts")).collect();
    let mut wide: Vec<&str> = names.iter().map(String::as_str).collect();
    wide.push("a.ts");
    let at = count(&times(4, &wide), &|p| p == "a.ts" || p == "z00.ts").pairs.len();
    assert_eq!(at, 1);
    wide.push("b.ts");
    let history = [times(4, &wide), times(1, &["a.ts"])].concat();
    let swept = count(&history, &|_| true);
    assert_eq!((swept.commits, swept.sweeps, swept.pairs.len()), (1, 4, 0));
}

#[test]
fn a_move_a_mode_change_and_a_deletion_are_not_changes_and_a_move_with_an_edit_is() {
    let t = |b: Option<&str>, a: Option<&str>| Touch { before: b.map(str::to_owned), after: a.map(str::to_owned) };
    let of =
        |entries: &[(&str, Touch)]| -> Commit { entries.iter().map(|(p, t)| ((*p).to_owned(), t.clone())).collect() };
    let moved = of(&[
        ("old/a.ts", t(Some("1"), None)),
        ("new/a.ts", t(None, Some("1"))),
        ("run.sh", t(Some("2"), Some("2"))),
        ("gone.ts", t(Some("3"), None)),
    ]);
    assert!(edited(&moved).is_empty());
    let edit = of(&[("old/a.ts", t(Some("1"), None)), ("new/a.ts", t(None, Some("9"))), ("b.ts", t(None, Some("4")))]);
    assert_eq!(edited(&edit), ["b.ts", "new/a.ts"]);
}

#[test]
fn strongest_first_weighs_the_commits_and_the_lower_share() {
    let history = [
        times(10, &["much1", "much2"]),
        times(5, &["tight1", "tight2"]),
        times(6, &["loose1", "loose2"]),
        times(5, &["loose1"]),
    ];
    // 10 × 100 %, 5 × 100 %, 6 × 55 %.
    let got = pairs(&history.concat());
    assert_eq!(got, ["much1+much2 10/10/10", "tight1+tight2 5/5/5", "loose1+loose2 6/11/6"]);
}

#[test]
fn a_test_a_document_and_upkeep_are_left_out_by_name_and_source_that_reads_alike_is_not() {
    let config = crate::engine::config::load_config(Path::new("/nonexistent-tidemark")).unwrap();
    for path in
        ["src/a.test.ts", "test/helper.ts", "src/lang/tests.rs", "README.md", "Cargo.lock", ".tidemark/baseline.json"]
    {
        assert!(!by_name(path, &config), "{path}");
    }
    for path in ["src/contest.ts", "src/testing.rs", "conf/limits.yaml", "src/lock.rs"] {
        assert!(by_name(path, &config), "{path}");
    }
}
