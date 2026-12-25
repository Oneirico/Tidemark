use super::super::{compare, next_entries};
use super::*;
use crate::checks::finding::Severity;

fn renames(all: &[(&str, &str)]) -> Vec<Rename> {
    all.iter().map(|(from, to)| Rename { from: (*from).to_owned(), to: (*to).to_owned() }).collect()
}

fn mark(entries: &[(&str, u32, Option<u64>)], floors: &[(&str, u64)]) -> Baseline {
    Baseline {
        entries: entries.iter().map(|(k, n, m)| ((*k).to_owned(), Entry::flat(*n, *m))).collect(),
        floors: floors.iter().map(|(k, f)| ((*k).to_owned(), *f)).collect(),
    }
}

/// Findings with the keys given, each `check|rule|file|key`.
fn found(keys: &[&str]) -> Vec<Finding> {
    keys.iter()
        .map(|k| {
            let p: Vec<&str> = k.splitn(4, '|').collect();
            Finding::new(p[0], p[1], Severity::Low, p[2], 1, p[3], "m")
        })
        .collect()
}

/// `was` moved by `all`, for a run of every check in it that found `keys`.
fn moved(was: &Baseline, all: &[(&str, &str)], keys: &[&str]) -> Moved {
    let ran: Vec<String> = was
        .entries
        .keys()
        .map(String::as_str)
        .chain(keys.iter().copied())
        .map(|k| k.split('|').next().unwrap().to_owned())
        .collect();
    let mut findings = found(keys);
    compare(&mut findings, Some(was), None);
    let floors = BTreeMap::new();
    apply(was, &renames(all), &Now::of(&findings, &floors, &ran))
}

/// The keys of `entry` alone after the renames `all`, in a run that found `keys`.
fn key(entry: &str, all: &[(&str, &str)], keys: &[&str]) -> String {
    let after = moved(&mark(&[(entry, 1, None)], &[]), all, keys);
    after.baseline.entries.into_keys().next().unwrap()
}

#[test]
fn an_entry_keeps_its_count_and_measure_under_the_new_path_and_the_rest_stay() {
    let was =
        mark(&[("size|file|a.js|file", 1, Some(500)), ("size|file|b.js|file", 1, Some(600))], &[("t|a.js|tests", 4)]);
    let after = moved(&was, &[("a.js", "c.js")], &["size|file|c.js|file"]);
    let want =
        mark(&[("size|file|c.js|file", 1, Some(500)), ("size|file|b.js|file", 1, Some(600))], &[("t|c.js|tests", 4)]);
    assert_eq!(after.baseline, want);
    let c = &after.carried[0];
    assert_eq!((c.from.as_str(), c.to.as_str(), c.entries, c.floors, c.landed), ("a.js", "c.js", 1, 1, 1));
}

#[test]
fn listed_measures_move_whole_and_two_that_meet_leave_the_smaller_at_each_rank() {
    let (from, to) = ("size|function|a.js|run", "size|function|c.js|run");
    let listed = |ms: &[u64]| Entry::of_measures(ms.to_vec());
    let mut was = mark(&[], &[]);
    was.entries.insert(from.to_owned(), listed(&[410, 170]));
    let after = moved(&was, &[("a.js", "c.js")], &[to]).baseline;
    assert_eq!(after.entries.get(to), Some(&listed(&[410, 170])));
    was.entries.insert(to.to_owned(), listed(&[300, 200, 90]));
    let after = moved(&was, &[("a.js", "c.js")], &[to]).baseline;
    assert_eq!(after.entries.into_iter().collect::<Vec<_>>(), [(to.to_owned(), listed(&[300, 170]))]);
}

#[test]
fn what_the_new_file_adds_is_new_and_is_not_recorded() {
    let was = mark(&[("e|any|a.js|any", 2, None)], &[]);
    let keys = ["e|any|c.js|any", "e|any|c.js|any", "e|any|c.js|any", "e|eval|c.js|eval"];
    let after = moved(&was, &[("a.js", "c.js")], &keys).baseline;
    let mut findings = found(&keys);
    compare(&mut findings, Some(&after), None);
    assert_eq!(findings.iter().map(Finding::is_new).collect::<Vec<_>>(), [false, false, true, true]);
    let next = next_entries(&findings, Some(&after), false, None);
    assert_eq!(next, mark(&[("e|any|c.js|any", 2, None)], &[]).entries);
}

#[test]
fn debt_accept_new_refuses_moves_with_its_file_and_no_more_of_it() {
    let was = mark(&[("hidden-unicode|bidi|a.js|bidi|u202e", 1, None)], &[]);
    let keys = ["hidden-unicode|bidi|c.js|bidi|u202e"; 2];
    let after = moved(&was, &[("a.js", "c.js")], &keys[..1]).baseline;
    let mut findings = found(&keys);
    findings.iter_mut().for_each(|f| f.no_accept = true);
    for accept_new in [false, true] {
        let next = next_entries(&findings, Some(&after), accept_new, None);
        assert_eq!(next, mark(&[(keys[0], 1, None)], &[]).entries);
    }
}

#[test]
fn two_that_meet_on_one_key_leave_the_stricter_never_the_sum() {
    let was =
        mark(&[("s|r|a.js|k", 5, Some(9)), ("s|r|c.js|k", 3, Some(12))], &[("t|a.js|tests", 4), ("t|c.js|tests", 2)]);
    let after = moved(&was, &[("a.js", "c.js")], &["s|r|c.js|k"]).baseline;
    assert_eq!(after, mark(&[("s|r|c.js|k", 3, Some(9))], &[("t|c.js|tests", 4)]));
}

#[test]
fn a_check_that_did_not_run_has_its_entries_moved_too() {
    let was = mark(&[("sarif:x|r|a.js|text of a.js", 2, None), ("sarif:x|r|b.js|see a.js", 1, None)], &[]);
    let floors = BTreeMap::new();
    let after = apply(&was, &renames(&[("a.js", "c.js")]), &Now::of(&[], &floors, &[]));
    let want = mark(&[("sarif:x|r|c.js|text of a.js", 2, None), ("sarif:x|r|b.js|see a.js", 1, None)], &[]);
    assert_eq!(after.baseline, want);
    let copy = mark(&[("duplication|copied|z.js|f copies a.js:f #1", 1, None)], &[]);
    let after = apply(&copy, &renames(&[("a.js", "c.js")]), &Now::of(&[], &floors, &[]));
    assert_eq!(after.baseline, mark(&[("duplication|copied|z.js|f copies c.js:f #1", 1, None)], &[]));
}

#[test]
fn a_copy_is_followed_whichever_side_moved_and_when_the_sides_swap() {
    let entry = "duplication|copied|m/b.js|g copies m/a.js:f #0f";
    for (from, to, now) in [
        ("m/b.js", "m/c.js", "duplication|copied|m/c.js|g copies m/a.js:f #0f"),
        ("m/a.js", "m/aa.js", "duplication|copied|m/b.js|g copies m/aa.js:f #0f"),
        ("m/a.js", "z.js", "duplication|copied|z.js|f copies m/b.js:g #0f"),
        ("m/b.js", "a.js", "duplication|copied|m/a.js|f copies a.js:g #0f"),
    ] {
        assert_eq!(key(entry, &[(from, to)], &[now]), now);
    }
    // Another copy, by its hash, is not this one: the entry stays where it fell.
    let other = "duplication|copied|m/b.js|g copies m/aa.js:f #ff";
    assert_eq!(key(entry, &[("m/a.js", "m/aa.js")], &[other]), entry);
}

#[test]
fn a_cycle_is_followed_by_its_members_wherever_it_is_filed() {
    let entry = "cycles|cycle|src/a.js|src/a,src/b";
    let now = "cycles|cycle|src/b.js|src/b,src/c";
    assert_eq!(key(entry, &[("src/a.js", "src/c.js")], &[now]), now);
    let now = "cycles|cycle|src/a.js|src/a,src/z";
    assert_eq!(key(entry, &[("src/b.js", "src/z.js")], &[now]), now);
    // A larger loop is another finding.
    let larger = "cycles|cycle|src/a.js|src/a,src/x,src/z";
    assert_eq!(key(entry, &[("src/b.js", "src/z.js")], &[larger]), entry);
    let folders = "cycles|cycle|src/a|src/a,src/b";
    let now = "cycles|cycle|src/b|src/b,src/c";
    assert_eq!(key(folders, &[("src/a/x.js", "src/c/x.js")], &[now]), now);
}

#[test]
fn a_renamed_file_s_own_relative_import_is_followed_to_its_new_spelling() {
    let entry = "layers|forbidden-import|src/ui/a.ts|no db|../db/x";
    let now = "layers|forbidden-import|src/ui/sub/a.ts|no db|../../db/x";
    assert_eq!(key(entry, &[("src/ui/a.ts", "src/ui/sub/a.ts")], &[now]), now);
    // The import's target moved as well, and is spelled without its extension.
    let both = [("src/ui/a.ts", "src/web/a.ts"), ("src/db/x.ts", "src/store/x.ts")];
    let now = "layers|forbidden-import|src/web/a.ts|no db|../store/x";
    assert_eq!(key(entry, &both, &[now]), now);
    // Another import is another finding: the entry moves by its path alone.
    let other = "layers|forbidden-import|src/ui/sub/a.ts|no db|../../db/y";
    let plain = "layers|forbidden-import|src/ui/sub/a.ts|no db|../db/x";
    assert_eq!(key(entry, &[("src/ui/a.ts", "src/ui/sub/a.ts")], &[other]), plain);
}

#[test]
fn a_finding_filed_once_is_followed_to_the_file_it_is_on_now() {
    let entry = "pairs|unpaired|src/a.py|routes|users";
    let now = "pairs|unpaired|src/b.py|routes|users";
    assert_eq!(key(entry, &[("src/a.py", "src/z.py")], &[now]), now);
    // On another file for a reason that is no rename: as without one.
    assert_eq!(key(entry, &[("src/x.py", "src/z.py")], &[now]), entry);
}

#[test]
fn a_path_inside_a_key_is_followed_where_the_check_writes_one() {
    let to = &[("lib/a b.py", "lib/ü.py")];
    for (entry, now) in [
        ("source-pins|pin|t.py|lib/a b.py", "source-pins|pin|t.py|lib/ü.py"),
        ("doc-overlap|copied-code|d.md|copies lib/a b.py", "doc-overlap|copied-code|d.md|copies lib/ü.py"),
        ("shapes|overlap|k.py|T ~ T (lib/a b.py)", "shapes|overlap|k.py|T ~ T (lib/ü.py)"),
        ("versions|disagrees|lib/a b.py|disagrees:lib/a b.py:x", "versions|disagrees|lib/ü.py|disagrees:lib/ü.py:x"),
        (
            "error-reporting|sdk-missing|p.json|init-missing:lib/a b.py",
            "error-reporting|sdk-missing|p.json|init-missing:lib/ü.py",
        ),
    ] {
        assert_eq!(key(entry, to, &[now]), now);
    }
    // Text of the code that happens to hold the path is not a name for it.
    let text = "test-mocks|subject|t.py|lib/a b.py";
    assert_eq!(key(text, to, &["test-mocks|subject|t.py|lib/ü.py"]), text);
}

#[test]
fn git_is_asked_only_when_a_file_is_gone_or_a_finding_of_several_files_changed() {
    let was = mark(
        &[("e|any|a.js|any", 1, None), ("duplication|copied|a.js|f copies b.js:f #1", 1, None)],
        &[("t|c.js|tests", 1)],
    );
    let why = |keys: &[&str], gone: &'static str| {
        let mut findings = found(keys);
        compare(&mut findings, Some(&was), None);
        let floors = BTreeMap::new();
        suspects(&was, &Now::of(&findings, &floors, &[]), |f| f != gone)
    };
    assert_eq!(why(&["e|any|x.js|any"], ""), None);
    assert_eq!(why(&[], "a.js").unwrap().gone, BTreeSet::from(["a.js".to_owned()]));
    assert_eq!(why(&[], "c.js").unwrap().gone, BTreeSet::from(["c.js".to_owned()]));
    assert!(why(&["duplication|copied|a.js|f copies z.js:f #1"], "").unwrap().crossed);
    // A second copy beside the one recorded: nothing is gone.
    let both = ["duplication|copied|a.js|f copies b.js:f #1", "duplication|copied|a.js|f copies z.js:f #1"];
    assert_eq!(why(&both, ""), None);
}
