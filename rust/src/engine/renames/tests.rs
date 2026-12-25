use super::*;

/// `n` lines, each its own.
fn body(name: &str, n: usize) -> String {
    (0..n).map(|i| format!("const {name}_{i} = compute({i});\n")).collect()
}

fn files(all: &[(&str, &str)]) -> Contents {
    all.iter().map(|(p, t)| ((*p).to_owned(), t.as_bytes().to_vec())).collect()
}

fn pairs(gone: &[(&str, &str)], fresh: &[(&str, &str)]) -> Vec<(String, String)> {
    pair(&files(gone), &files(fresh)).into_iter().map(|r| (r.from, r.to)).collect()
}

fn one(from: &str, to: &str) -> Vec<(String, String)> {
    vec![(from.to_owned(), to.to_owned())]
}

#[test]
fn the_same_content_is_a_rename_however_small() {
    assert_eq!(pairs(&[("a.js", "x\n")], &[("b.js", "x\n")]), one("a.js", "b.js"));
    assert_eq!(pairs(&[("a.js", "x\n")], &[("b.js", "y\n")]), []);
}

#[test]
fn small_edits_reindentation_and_line_endings_are_still_a_rename() {
    let was = body("a", 40);
    let edited = was.replace("compute(3)", "compute(33)") + "const more = 1;\n";
    assert_eq!(pairs(&[("a.js", &was)], &[("b.js", &edited)]), one("a.js", "b.js"));
    let crlf = was.replace("const", "    const").replace('\n', "\r\n");
    assert_eq!(pairs(&[("a.js", &was)], &[("b.js", &crlf)]), one("a.js", "b.js"));
}

#[test]
fn three_quarters_alike_is_a_rename_and_less_is_not() {
    // Lines of one length, so that a share of lines is a share of weight.
    let line = |tag: &str, i: usize| format!("{tag}{i:03} = {i:03}\n");
    let was: String = (0..100).map(|i| line("a", i)).collect();
    let with = |kept: usize| (0..100).map(|i| line(if i < kept { "a" } else { "b" }, i)).collect::<String>();
    assert_eq!(pairs(&[("a", &was)], &[("b", &with(75))]), one("a", "b"));
    assert_eq!(pairs(&[("a", &was)], &[("b", &with(74))]), []);
}

#[test]
fn a_file_split_in_two_is_no_rename() {
    let (x, y) = (body("x", 40), body("y", 40));
    assert_eq!(pairs(&[("a.js", &format!("{x}{y}"))], &[("x.js", &x), ("y.js", &y)]), []);
}

#[test]
fn below_twenty_lines_boilerplate_is_not_enough() {
    let head = body("licence", 17);
    let (a, b) = (format!("{head}let a = 1;\n"), format!("{head}let b = 2;\n"));
    assert_eq!(pairs(&[("a.js", &a)], &[("b.js", &b)]), []);
    // Brackets and blank lines do not make a file long.
    let padded = |s: &str| format!("{s}{}", "}\n\n".repeat(20));
    assert_eq!(pairs(&[("a.js", &padded(&a))], &[("b.js", &padded(&b))]), []);
    let head = body("licence", 19);
    let (a, b) = (format!("{head}let a = 1;\n"), format!("{head}let b = 2;\n"));
    assert_eq!(pairs(&[("a.js", &a)], &[("b.js", &b)]), one("a.js", "b.js"));
}

#[test]
fn one_file_moves_to_one_file_the_most_alike_first() {
    let was = body("a", 40);
    let near = was.replace("compute(3)", "compute(33)");
    let far = near.replace("compute(4)", "compute(44)").replace("compute(5)", "compute(55)");
    assert_eq!(pairs(&[("a.js", &was)], &[("b.js", &far), ("c.js", &near)]), one("a.js", "c.js"));
    // The other way: two that are gone, one new; the unlike one goes nowhere.
    assert_eq!(pairs(&[("a.js", &far), ("b.js", &near)], &[("c.js", &was)]), one("b.js", "c.js"));
}

#[test]
fn a_directory_s_identical_files_keep_their_names() {
    let gone = [("lib/a/__init__.py", ""), ("lib/b/__init__.py", ""), ("lib/z.py", "")];
    let fresh = [("src/b/__init__.py", ""), ("src/a/__init__.py", ""), ("src/z.py", "")];
    let got = pairs(&gone, &fresh);
    let want = [one("lib/a/__init__.py", "src/a/__init__.py"), one("lib/b/__init__.py", "src/b/__init__.py")];
    assert_eq!(got, [want.concat(), one("lib/z.py", "src/z.py")].concat());
}

#[test]
fn of_two_copies_one_is_the_rename_whatever_the_order() {
    let was = body("a", 30);
    let got = pairs(&[("a.js", &was)], &[("z.js", &was), ("b.js", &was)]);
    assert_eq!(got, one("a.js", "b.js"));
}

/// Every way to pair a few equal files, against `take`'s own order.
#[test]
fn equal_files_are_paired_as_the_order_of_all_pairs_would() {
    let names = ["x.py", "a/x.py", "b/x.py", "a/b/x.py", "c/b/x.py", "a/b/y.py", "z/a/x.py", "y.py", "b/c/a/x.py"];
    for mask in 1u32..1 << names.len() {
        let mine = |bit: bool| names.iter().enumerate().filter(move |(i, _)| ((mask >> i) & 1 == 1) == bit);
        let from: Vec<&str> = mine(true).map(|(_, n)| *n).collect();
        let to: BTreeSet<String> = mine(false).map(|(_, n)| format!("new/{n}")).collect();
        let mut from = from;
        from.sort_unstable();
        let all = from.iter().flat_map(|f| to.iter().map(|t| matched(0, f, t))).collect();
        let (mut slow, mut taken) = (BTreeMap::new(), BTreeSet::new());
        take(all, &mut slow, &mut taken);
        let quick: BTreeMap<&str, &str> =
            by_end(from.clone(), to.iter().map(String::as_str).collect()).into_iter().collect();
        assert_eq!(quick, slow, "{from:?} {to:?}");
    }
}

#[test]
fn a_folder_of_thousands_of_empty_files_is_paired_one_to_one() {
    let at = |dir: &str| (0..20_000).map(|i| (format!("{dir}/p{i}/__init__.py"), Vec::new())).collect::<Contents>();
    let found = pair(&at("old"), &at("new"));
    assert_eq!(found.len(), 20_000);
    assert!(found.iter().all(|r| r.from.replacen("old", "new", 1) == r.to));
}
