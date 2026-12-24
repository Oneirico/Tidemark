use super::*;

const WINDOW: HotWindow = HotWindow { since: "30d", from: "2025-10-09T00:00:00Z" };

/// A pair of `a` with a file of its own, so that no two of them share one.
fn pair(a: &str, link: &'static str, through: Option<&str>) -> Pair {
    let files = [Coupled::new(a, 5, 6), Coupled::new(&format!("{a}.z.py"), 5, 5)];
    Pair { commits: 5, files, link, through: through.map(str::to_owned) }
}

fn coupling(pairs: Vec<Pair>) -> Coupling {
    Coupling { commits: 40, sweeps: 2, pairs, ..Coupling::new(50, 4, 50) }
}

#[test]
fn text_shows_the_hidden_pairs_first_and_counts_those_an_import_joins() {
    let c = coupling(vec![
        pair("a.ts", "import", None),
        pair("b.yaml", "unknown", None),
        pair("c.ts", "indirect", Some("mid.ts")),
        pair("d.ts", "none", None),
    ]);
    let want = "
files that change together in 30d (since 2025-10-09T00:00:00Z) — 40 commits counted, 2 of more than 50 files left out; a pair has 4 commits or more, 50 % or more of each file's; report only
  no import between them
      5 commits   83 % 100 %  d.ts · d.ts.z.py
  joined only through a third file
      5 commits   83 % 100 %  c.ts · c.ts.z.py  (through mid.ts)
  import not known: Tidemark does not follow the imports of one of them, or cannot tell
      5 commits   83 % 100 %  b.yaml · b.yaml.z.py
  1 pair that an import joins is listed only in `--format json`";
    assert_eq!(coupling_text(&c, WINDOW).join("\n"), want);
}

#[test]
fn a_long_list_says_how_many_are_not_shown_and_ten_are_all_shown() {
    let of = |n: usize| coupling((0..n).map(|i| pair(&format!("f{i:02}.ts"), "none", None)).collect());
    assert!(coupling_text(&of(12), WINDOW).join("\n").contains("…and 2 more; every pair is in --format json"));
    assert!(!coupling_text(&of(10), WINDOW).join("\n").contains("more; every pair"));
    assert!(coupling_markdown(&of(12), WINDOW).join("\n").contains("…and 2 more; every pair is in `--format json`."));
}

#[test]
fn no_pairs_and_nothing_counted_are_told_apart() {
    let none = coupling_text(&coupling(Vec::new()), WINDOW).join("\n");
    assert!(none.contains(" — none; 40 commits counted"), "{none}");
    let shallow = Coupling { not_counted: Some("a shallow clone"), ..coupling(Vec::new()) };
    let text = coupling_text(&shallow, WINDOW).join("\n");
    assert!(text.ends_with(": not counted — a shallow clone") && !text.contains("none"), "{text}");
}

#[test]
fn markdown_is_a_table_a_path_cannot_break() {
    let c = coupling(vec![pair("a|b_c.ts", "indirect", Some("m.ts"))]);
    let md = coupling_markdown(&c, WINDOW).join("\n");
    assert!(md.contains("\n| Commits | File | Changes with |\n|---:|---|---|\n"), "{md}");
    assert!(md.contains("\n| 5 | a\\|b\\_c.ts (83 %) | a\\|b\\_c.ts.z.py (100 %), through m.ts |"), "{md}");
}

/// `n` files, every two of which are a pair.
fn all_together(n: usize, link: &'static str, through: Option<&str>) -> Vec<Pair> {
    let name = |i: usize| format!("p{i}.rs");
    let two = |i: usize, j: usize| {
        let files = [Coupled::new(&name(i), 4, 4), Coupled::new(&name(j), 4, 5)];
        Pair { commits: 4, files, link, through: through.map(str::to_owned) }
    };
    (0..n).flat_map(|i| (i + 1..n).map(move |j| (i, j))).map(|(i, j)| two(i, j)).collect()
}

#[test]
fn a_group_is_one_row_of_the_ten_and_leaves_room_for_the_next_finding() {
    let mut pairs = all_together(6, "none", None);
    pairs.push(pair("other.ts", "none", None));
    let text = coupling_text(&coupling(pairs.clone()), WINDOW).join("\n");
    let group = "     4+ commits        80 %+  any two of 6: p0.rs · p1.rs · p2.rs · p3.rs · p4.rs · p5.rs\n";
    assert!(text.contains(group), "{text}");
    assert!(text.ends_with("other.ts · other.ts.z.py"), "{text}");
    let md = coupling_markdown(&coupling(pairs), WINDOW).join("\n");
    assert!(md.contains("\n| 4+ | any two of 6 (80 % or more) | p0.rs, p1.rs, p2.rs, p3.rs, p4.rs, p5.rs |\n"), "{md}");
}

#[test]
fn a_long_group_names_six_files_and_the_file_between() {
    let text = coupling_text(&coupling(all_together(8, "indirect", Some("mod.rs"))), WINDOW).join("\n");
    assert!(
        text.ends_with("any two of 8: p0.rs · p1.rs · p2.rs · p3.rs · p4.rs · p5.rs and 2 more  (through mod.rs)"),
        "{text}"
    );
}
