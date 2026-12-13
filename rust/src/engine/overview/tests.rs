use super::classes::{counts, largest};
use super::round::{bands, directory_of};
use super::*;

fn class(file: &str, name: &str, kind: &str, methods: u64, code_lines: u64) -> ClassRow {
    ClassRow { file: file.to_owned(), name: name.to_owned(), kind: kind.to_owned(), methods, code_lines, line: 1 }
}

#[test]
fn a_band_holds_both_its_ends_and_the_top_band_is_open() {
    let got = bands(&COMPLEXITY_BANDS, [1, 5, 6, 25, 26, 400].into_iter());
    let n: Vec<usize> = got.iter().map(|b| b.functions).collect();
    assert_eq!(n, [2, 1, 0, 1, 2]);
    let params = bands(&PARAMETER_BANDS, [0, 2, 3, 8, 9].into_iter());
    assert_eq!(params.iter().map(|b| b.functions).collect::<Vec<_>>(), [2, 1, 1, 1]);
    assert_eq!(params.last().map(|b| (b.from, b.to)), Some((9, None)));
}

#[test]
fn a_finding_at_the_root_is_in_the_dot_directory() {
    assert_eq!(directory_of("src/a/b.py"), "src");
    assert_eq!(directory_of("setup.py"), ".");
    assert_eq!(directory_of(""), ".");
}

#[test]
fn classes_are_counted_by_kind_with_every_kind_present() {
    let all = [
        class("a.py", "Point", "record", 0, 3),
        class("a.py", "Oops", "exception", 0, 2),
        class("a.py", "Handler", "class", 4, 30),
        class("b.py", "Colour", "enum", 0, 4),
        class("b.py", "Weird", "something-new", 1, 2),
    ];
    let c = counts(&all);
    assert_eq!((c.record, c.exception, c.interface, c.enumeration, c.class), (1, 1, 0, 1, 2));
    let json = serde_json::to_value(c).unwrap();
    assert_eq!(json, serde_json::json!({ "record": 1, "exception": 1, "interface": 0, "enum": 1, "class": 2 }));
}

#[test]
fn the_largest_classes_have_the_most_methods_then_lines_then_path() {
    let all = [
        class("b.py", "Small", "class", 1, 50),
        class("a.py", "Big", "class", 9, 10),
        class("c.py", "Tie", "class", 1, 50),
        class("a.py", "Long", "class", 1, 80),
    ];
    let names: Vec<String> = largest(&all, 3).into_iter().map(|c| c.name).collect();
    assert_eq!(names, ["Big", "Long", "Small"]);
    let row = serde_json::to_value(&all[1]).unwrap();
    assert_eq!(
        row,
        serde_json::json!({ "file": "a.py", "name": "Big", "kind": "class", "methods": 9, "codeLines": 10, "line": 1 })
    );
}
