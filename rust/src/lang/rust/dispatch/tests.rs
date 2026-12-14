use std::time::Duration;

use super::{BRANCHES, LOOKUPS, subject, tag};
use crate::lang::{RUST, captures, compile, parse};

#[test]
fn every_query_compiles_on_the_rust_grammar() {
    for q in [BRANCHES, LOOKUPS] {
        assert_eq!(compile(&RUST, "a.rs", q), Ok(()), "{q}");
    }
}

/// Each branch in `text`: its subject and its tag, where the pack reads one.
fn branches(text: &str) -> Vec<(String, String)> {
    let parsed = parse(&RUST, "a.rs", text, Duration::from_secs(5));
    assert!(parsed.issues.is_empty(), "{:?}", parsed.issues);
    let t = parsed.tree.unwrap();
    let mut out: Vec<(String, String)> = captures(&RUST, "a.rs", &t, text, BRANCHES)
        .iter()
        .filter_map(|m| Some((subject(m.get("subject")?, text)?, tag(m.get("tag")?, text)?)))
        .collect();
    out.sort();
    out.dedup();
    out
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter().map(|(s, t)| ((*s).to_owned(), (*t).to_owned())).collect()
}

#[test]
fn a_match_on_a_string_reads_every_arm_and_every_member_of_an_or() {
    let text = "fn f(c: &Cmd) {\n    match c.name.as_str() {\n        \"add\" | \"plus\" | \"sum\" | \"total\" => 1,\n\
                \"rm\" => 2,\n        _ => 0,\n    };\n}\n";
    let want = [("c.name", "add"), ("c.name", "plus"), ("c.name", "rm"), ("c.name", "sum"), ("c.name", "total")];
    assert_eq!(branches(text), pairs(&want));
}

#[test]
fn a_getter_is_read_as_the_field_it_exposes_and_an_equality_either_way_round() {
    let text = "fn f(n: Node) {\n    if n.kind() == \"call\" {}\n    if \"name\" != n.kind() {}\n}\n";
    assert_eq!(branches(text), pairs(&[("n.kind", "call"), ("n.kind", "name")]));
}

#[test]
fn a_variant_is_a_tag_in_a_match_with_a_catch_all_and_in_an_equality() {
    let text = "fn f(k: Kind) {\n    match k {\n        Kind::A => 1,\n        Kind::B(x) => 2,\n        Kind::C { .. } => 3,\n\
                rest => 0,\n    };\n    if k == ast::Kind::D {}\n}\n";
    let want = [("k", "Kind::A"), ("k", "Kind::B"), ("k", "Kind::C"), ("k", "Kind::D")];
    assert_eq!(branches(text), pairs(&want));
}

#[test]
fn an_exhaustive_match_on_variants_is_the_compilers_and_self_is_no_vocabulary() {
    // A new variant fails the build at this match: no branch is missed quietly.
    let text = "fn f(k: Kind) {\n    match k {\n        Kind::A => 1,\n        Kind::B => 2,\n        None => 3,\n    };\n\
                match k {\n        Self::A => 1,\n        _ => 0,\n    };\n    match k {\n        Kind::C => 1,\n\
                _ if k.big() => 2,\n        Kind::D => 0,\n    };\n}\n";
    assert!(branches(text).is_empty(), "{:?}", branches(text));
}

#[test]
fn a_call_or_the_environment_is_no_subject() {
    let text = "fn f() {\n    if env::var(\"A\") == \"a\" {}\n    if parse(x) == \"b\" {}\n}\n";
    assert!(branches(text).is_empty(), "{:?}", branches(text));
}
