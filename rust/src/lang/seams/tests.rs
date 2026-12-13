use std::time::Duration;

use super::*;
use crate::lang::gates::descendants;
use crate::lang::{pack_of, packs, parse};

#[test]
fn a_name_is_matched_bare() {
    assert_eq!(bare("crate::db::Store<T>"), "Store");
    assert_eq!(bare("db.Store[int]"), "Store");
    assert_eq!(bare(" Shape "), "Shape");
}

/// What every node of `text` implements, as `seam by`.
fn implemented(path: &str, text: &str) -> Vec<String> {
    let pack = pack_of(path).unwrap();
    let parsed = parse(pack, path, text, Duration::from_secs(5));
    assert!(parsed.issues.is_empty(), "{path}");
    let tree = parsed.tree.unwrap();
    let seams = pack.caps.seams.unwrap();
    let found = descendants(tree.root_node()).into_iter().flat_map(|n| (seams.implements)(n, text));
    found.map(|i| format!("{} {}{}", i.seam, i.by, if i.open { " open" } else { "" })).collect()
}

#[test]
fn javascript_reads_a_class_heritage_without_typescript_clauses() {
    assert_eq!(implemented("a.js", "class C extends Base {}\n"), ["Base C"]);
    assert_eq!(implemented("a.ts", "class C extends A implements B, n.D<X> {}\n"), ["A C", "B C", "D C"]);
}

#[test]
fn a_blanket_impl_is_open_and_a_concrete_one_is_not() {
    assert_eq!(implemented("a.rs", "impl<T: Copy> Tr for T {}\nimpl<T> Tr for Vec<T> {}\n"), ["Tr T open", "Tr Vec"]);
}

#[test]
fn every_pack_but_the_shell_and_go_has_seams() {
    // Go's interfaces are satisfied implicitly: not read yet (#41).
    let with: Vec<&str> = packs().iter().filter(|p| p.caps.seams.is_some()).map(|p| p.id).collect();
    assert_eq!(with.len(), packs().len() - 2, "{with:?}");
    assert!(!with.contains(&"shell") && !with.contains(&"go"));
}
