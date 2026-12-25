//! What depends on a change (#203, ADR-0006 §2.7): the files that import a
//! changed file, how many reach it at any depth, and the tier read from the
//! first. Each rule with the nearest case that must not trip it.
use super::tests::{Tree, draw, modified, settings, tree};
use super::*;
use crate::engine::config::Tiers;

/// `src/hub.ts`, imported by `users` source files, and `src/quiet.ts`, which
/// only a test and a helper import.
fn hub(users: usize) -> Tree {
    let mut entries: Vec<(String, String)> = vec![
        ("src/hub.ts".to_owned(), "export const hub = 1;\n".to_owned()),
        ("src/quiet.ts".to_owned(), "export const quiet = 1;\n".to_owned()),
        ("test/quiet.test.ts".to_owned(), "import { quiet } from \"../src/quiet\";\n".to_owned()),
        ("test/helpers/make.ts".to_owned(), "import { quiet } from \"../../src/quiet\";\n".to_owned()),
        ("test/hub.test.ts".to_owned(), "import { hub } from \"../src/hub\";\n".to_owned()),
    ];
    for i in 0..users {
        entries.push((format!("src/u{i:02}.ts"), "import { hub } from \"./hub\";\n".to_owned()));
    }
    let borrowed: Vec<(&str, &str)> = entries.iter().map(|(r, t)| (r.as_str(), t.as_str())).collect();
    tree(&borrowed)
}

/// (file, tier, direct dependents, transitive count) of each entry.
fn rows(m: &Impact) -> Vec<(&str, Tier, Vec<&str>, usize)> {
    m.radius
        .files
        .iter()
        .map(|d| (d.file.as_str(), d.tier, d.direct.iter().map(String::as_str).collect(), d.transitive))
        .collect()
}

fn tier_of(m: &Impact, file: &str) -> Option<Tier> {
    m.radius.files.iter().find(|d| d.file == file).map(|d| d.tier)
}

#[test]
fn a_file_many_import_is_high_and_one_only_tests_import_is_none() {
    let m = draw(&hub(20), &modified(&["src/hub.ts", "src/quiet.ts"]), &settings(Vec::new()));
    let hub = &m.radius.files[0];
    assert_eq!((hub.file.as_str(), hub.tier, hub.direct.len(), hub.transitive), ("src/hub.ts", Tier::High, 20, 20));
    assert_eq!(hub.direct.first().map(String::as_str), Some("src/u00.ts"));
    assert!(hub.direct.is_sorted(), "{:?}", hub.direct);
    // The nearest false positive: a test and a helper import it, and neither
    // is code that depends on it. Both tests are still in `tests`.
    assert_eq!(rows(&m)[1], ("src/quiet.ts", Tier::None, vec![], 0));
    assert_eq!(m.tests.len(), 2);
    assert_eq!((m.radius.tier, m.radius.dependents), (Tier::High, 20), "the change is as high as its highest file");
}

#[test]
fn a_tier_starts_at_its_threshold_and_not_one_below() {
    let tier =
        |users: usize| tier_of(&draw(&hub(users), &modified(&["src/hub.ts"]), &settings(Vec::new())), "src/hub.ts");
    assert_eq!(tier(0), Some(Tier::None));
    assert_eq!(tier(1), Some(Tier::Low));
    assert_eq!(tier(4), Some(Tier::Low));
    assert_eq!(tier(5), Some(Tier::Medium));
    assert_eq!(tier(19), Some(Tier::Medium));
    assert_eq!(tier(20), Some(Tier::High));
}

#[test]
fn thresholds_from_the_config_are_honoured_and_written_back() {
    let t = hub(3);
    let changed = modified(&["src/hub.ts"]);
    let by_default = draw(&t, &changed, &settings(Vec::new()));
    assert_eq!((by_default.radius.tier, &by_default.radius.thresholds), (Tier::Low, &Tiers::default()));
    let tiers = Tiers { low: 2, medium: 3, high: 4 };
    let m = draw(&t, &changed, &ImpactSettings { tiers: tiers.clone(), ..settings(Vec::new()) });
    assert_eq!((m.radius.tier, &m.radius.thresholds), (Tier::Medium, &tiers));
    let strict = ImpactSettings { tiers: Tiers { low: 4, medium: 5, high: 6 }, ..settings(Vec::new()) };
    assert_eq!(draw(&t, &changed, &strict).radius.tier, Tier::None, "three importers, and low starts at four");
}

#[test]
fn a_file_reached_by_two_paths_is_counted_once() {
    let t = tree(&[
        ("src/base.ts", "export const base = 1;\n"),
        ("src/left.ts", "import { base } from \"./base\";\nexport const left = base;\n"),
        ("src/right.ts", "import { base } from \"./base\";\nexport const right = base;\n"),
        ("src/top.ts", "import { left } from \"./left\";\nimport { right } from \"./right\";\n"),
        ("src/apart.ts", "export const apart = 1;\n"),
    ]);
    let m = draw(&t, &modified(&["src/base.ts", "src/left.ts"]), &settings(Vec::new()));
    assert_eq!(
        rows(&m),
        [
            ("src/base.ts", Tier::Low, vec!["src/left.ts", "src/right.ts"], 3),
            ("src/left.ts", Tier::Low, vec!["src/top.ts"], 1),
        ]
    );
    // `top` depends on both changed files and is one file; `left` is itself
    // changed, so it is being read already.
    assert_eq!(m.radius.dependents, 2);
}

#[test]
fn two_files_that_import_each_other_end_the_walk_and_neither_is_its_own_dependent() {
    let t = tree(&[
        ("src/a.ts", "import { b } from \"./b\";\nexport const a = 1;\n"),
        ("src/b.ts", "import { a } from \"./a\";\nexport const b = 1;\n"),
        ("src/c.ts", "import { a } from \"./a\";\n"),
        ("src/self.ts", "import { me } from \"./self\";\nexport const me = 1;\n"),
    ]);
    let m = draw(&t, &modified(&["src/a.ts", "src/self.ts"]), &settings(Vec::new()));
    assert_eq!(
        rows(&m),
        [("src/a.ts", Tier::Low, vec!["src/b.ts", "src/c.ts"], 2), ("src/self.ts", Tier::None, vec![], 0)]
    );
}

#[test]
fn the_walk_passes_through_a_helper_without_counting_it_and_never_past_a_test() {
    let t = tree(&[
        ("src/core.ts", "export const core = 1;\n"),
        ("test/helpers/make.ts", "import { core } from \"../../src/core\";\nexport const make = core;\n"),
        ("src/dev.ts", "import { make } from \"../test/helpers/make\";\n"),
        ("src/core.test.ts", "import { core } from \"./core\";\nexport const shared = core;\n"),
        ("src/odd.ts", "import { shared } from \"./core.test\";\n"),
    ]);
    let m = draw(&t, &modified(&["src/core.ts", "test/helpers/make.ts"]), &settings(Vec::new()));
    assert_eq!(
        rows(&m),
        [
            // `dev` is reached through the helper; `odd` only through a test.
            ("src/core.ts", Tier::None, vec![], 1),
            // A changed helper has an entry, of the code that is not test code.
            ("test/helpers/make.ts", Tier::Low, vec!["src/dev.ts"], 1),
        ]
    );
}

#[test]
fn a_deleted_file_a_test_and_a_file_the_map_cannot_place_have_no_entry() {
    let t = tree(&[
        ("src/kept.ts", "export const kept = 1;\n"),
        ("src/user.ts", "import { kept } from \"./kept\";\n"),
        ("src/kept.test.ts", "import { kept } from \"./kept\";\n"),
        ("scripts/run.sh", "source \"$1\"\n"),
        ("scripts/lib.sh", "echo lib\n"),
    ]);
    let changed = [
        ("scripts/lib.sh", Status::Modified),
        ("src/gone.ts", Status::Deleted),
        ("src/kept.test.ts", Status::Modified),
        ("src/kept.ts", Status::Modified),
    ];
    let m = draw(&t, &changed, &settings(Vec::new()));
    assert_eq!(m.unmapped, ["scripts/lib.sh"], "`$1` may name it: the map must not say nothing depends on it");
    assert_eq!(rows(&m), [("src/kept.ts", Tier::Low, vec!["src/user.ts"], 1)]);
}

#[test]
fn a_file_no_pack_reads_has_an_entry_only_when_a_file_imports_it() {
    let t = tree(&[
        ("src/data.json", "{}"),
        ("src/page.ts", "import d from \"./data.json\";\nexport const p = d;\n"),
        ("docs/notes.md", "# Notes\n"),
        ("src/alone.json", "{}"),
        ("test/alone.test.ts", "import a from \"../src/alone.json\";\n"),
    ]);
    let m = draw(&t, &modified(&["docs/notes.md", "src/alone.json", "src/data.json"]), &settings(Vec::new()));
    assert_eq!(rows(&m), [("src/data.json", Tier::Low, vec!["src/page.ts"], 1)]);
}

#[test]
fn a_change_with_nothing_to_depend_on_is_none() {
    let t = tree(&[("docs/notes.md", "# Notes\n")]);
    let m = draw(&t, &modified(&["docs/notes.md"]), &settings(Vec::new()));
    assert_eq!((m.radius.tier, m.radius.dependents, m.radius.files.len()), (Tier::None, 0, 0));
}
