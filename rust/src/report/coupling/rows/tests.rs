use super::super::Coupled;
use super::*;

/// Pairs written `a b commits`, each file's own commits being 10.
fn pairs(written: &[(&str, &str, u32)]) -> Vec<Pair> {
    let one = |(a, b, n): &(&str, &str, u32)| {
        let files = [Coupled::new(a, *n, 10), Coupled::new(b, *n, 10)];
        Pair { commits: *n, files, link: "none", through: None }
    };
    written.iter().map(one).collect()
}

/// Each row's files, with its fewest commits.
fn shown(written: &[(&str, &str, u32)]) -> Vec<String> {
    let pairs = pairs(written);
    let refs: Vec<&Pair> = pairs.iter().collect();
    rows(&refs).iter().map(|r| format!("{} {} {}", r.files.join("+"), r.commits, r.share)).collect()
}

#[test]
fn four_files_that_all_pair_are_one_row_with_what_holds_of_any_two() {
    let four = [("a", "b", 9), ("c", "d", 8), ("a", "c", 7), ("a", "d", 7), ("b", "c", 6), ("b", "d", 5)];
    assert_eq!(shown(&four), ["a+b+c+d 5 0.5"]);
}

#[test]
fn a_chain_is_not_a_group() {
    assert_eq!(shown(&[("a", "b", 9), ("b", "c", 8)]), ["a+b 9 0.9", "b+c 8 0.8"]);
}

#[test]
fn groups_that_overlap_are_a_row_each_and_no_pair_is_lost() {
    // Every two of a, b, c, d and e but d and e.
    let written = [
        ("a", "b", 9),
        ("a", "c", 9),
        ("b", "c", 9),
        ("a", "d", 8),
        ("a", "e", 7),
        ("b", "d", 7),
        ("b", "e", 7),
        ("c", "d", 7),
        ("c", "e", 6),
    ];
    assert_eq!(shown(&written), ["a+b+c+d 7 0.7", "a+e+b+c 6 0.6"]);
}

#[test]
fn the_strongest_partner_joins_first_and_the_same_pairs_give_the_same_rows() {
    // c and d both pair with a and b, not with each other: c, the stronger, joins.
    let written = [("a", "b", 9), ("a", "c", 8), ("a", "d", 7), ("b", "d", 7), ("b", "c", 6)];
    let want = ["a+b+c 6 0.6", "a+d+b 7 0.7"];
    for _ in 0..20 {
        assert_eq!(shown(&written), want);
    }
}
