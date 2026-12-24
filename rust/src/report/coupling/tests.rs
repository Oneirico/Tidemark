use super::*;

const WINDOW: HotWindow = HotWindow { since: "30d", from: "2025-10-09T00:00:00Z" };

fn pair(a: &str, link: &'static str, through: Option<&str>) -> Pair {
    let files = [Coupled::new(a, 5, 6), Coupled::new("z.py", 5, 5)];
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
      5 commits   83 % 100 %  d.ts · z.py
  joined only through a third file
      5 commits   83 % 100 %  c.ts · z.py  (through mid.ts)
  import not known: Tidemark does not follow the imports of one of them, or cannot tell
      5 commits   83 % 100 %  b.yaml · z.py
  1 pair that an import joins is listed only in `--format json`";
    assert_eq!(coupling_text(&c, WINDOW).join("\n"), want);
}

#[test]
fn a_long_list_says_how_many_are_not_shown_and_ten_are_all_shown() {
    let of = |n: usize| coupling((0..n).map(|i| pair(&format!("f{i:02}.ts"), "none", None)).collect());
    assert!(coupling_text(&of(12), WINDOW).join("\n").contains("…and 2 more in --format json"));
    assert!(!coupling_text(&of(10), WINDOW).join("\n").contains("more in --format json"));
    assert!(coupling_markdown(&of(12), WINDOW).join("\n").contains("…and 2 more in `--format json`."));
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
    assert!(md.contains("\n| 5 | a\\|b\\_c.ts (83 %) | z.py (100 %), through m.ts |"), "{md}");
}
