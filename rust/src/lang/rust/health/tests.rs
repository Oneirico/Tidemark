//! The queries over Rust source, measured per function the way `complexity`
//! walks a tree: a node belongs to the nearest function holding it. The check
//! itself sits above this layer, so its walk is restated here in miniature.
use std::collections::{BTreeMap, HashSet};
use std::time::Duration;

use tree_sitter::{Node, Tree};

use super::CAP;
use crate::lang::{RUST, captures, parse, text_of};

fn tree(text: &str) -> Tree {
    let parsed = parse(&RUST, "a.rs", text, Duration::from_secs(5));
    assert!(parsed.issues.is_empty(), "{:?}", parsed.issues);
    parsed.tree.unwrap()
}

fn nodes<'t>(tree: &'t Tree, text: &str, query: &'static str, name: &str) -> Vec<Node<'t>> {
    let mut seen = HashSet::new();
    let found = captures(&RUST, "a.rs", tree, text, query);
    found.iter().flat_map(|c| c.all(name)).filter(|n| seen.insert(n.id())).collect()
}

/// The function holding `node`, by name, and that function's node id.
fn owner(node: Node, text: &str) -> Option<(String, usize)> {
    let describe = RUST.caps.functions.unwrap().describe;
    std::iter::successors(node.parent(), Node::parent).find_map(|n| describe(n, text).map(|f| (f.name, n.id())))
}

/// 1 + decisions, per function.
fn complexity(text: &str) -> BTreeMap<String, usize> {
    let tree = tree(text);
    let mut out = BTreeMap::new();
    for f in crate::lang::functions::functions_of(&RUST, &tree, text) {
        out.insert(f.name, 1);
    }
    for d in nodes(&tree, text, CAP.unwrap().decisions, "decision") {
        *out.entry(owner(d, text).unwrap().0).or_default() += 1;
    }
    out
}

/// The deepest control block, per function that has one.
fn nesting(text: &str) -> BTreeMap<String, usize> {
    let tree = tree(text);
    let h = CAP.unwrap();
    let chained: HashSet<usize> = nodes(&tree, text, h.blocks, "chained").iter().map(Node::id).collect();
    let blocks: HashSet<usize> =
        nodes(&tree, text, h.blocks, "block").iter().map(Node::id).filter(|id| !chained.contains(id)).collect();
    let mut out = BTreeMap::new();
    for b in nodes(&tree, text, h.blocks, "block").into_iter().filter(|b| blocks.contains(&b.id())) {
        let (name, at) = owner(b, text).unwrap();
        let depth = std::iter::successors(Some(b), Node::parent)
            .take_while(|n| n.id() != at)
            .filter(|n| blocks.contains(&n.id()))
            .count();
        let deepest = out.entry(name).or_default();
        *deepest = depth.max(*deepest);
    }
    out
}

/// (condition, boolean operators in it), in source order.
fn conditions(text: &str) -> Vec<(String, usize)> {
    let tree = tree(text);
    let h = CAP.unwrap();
    let ops = nodes(&tree, text, h.booleans, "operator");
    let mut out: Vec<(String, usize)> = nodes(&tree, text, h.conditions, "condition")
        .iter()
        .map(|c| {
            let inside = ops.iter().filter(|o| c.byte_range().contains(&o.start_byte())).count();
            (text_of(c, text).to_owned(), inside)
        })
        .collect();
    out.sort();
    out
}

fn stubs(text: &str) -> Vec<String> {
    let tree = tree(text);
    nodes(&tree, text, CAP.unwrap().stubs.not_implemented, "stub").iter().map(|s| text_of(s, text).to_owned()).collect()
}

fn of(pairs: &[(&str, usize)]) -> BTreeMap<String, usize> {
    pairs.iter().map(|(k, v)| ((*k).to_owned(), *v)).collect()
}

#[test]
fn branches_loops_arms_guards_let_else_and_short_circuits_are_decisions() {
    let text = r"
fn route(a: Option<u8>, b: bool, c: bool) -> u8 {
    if b { x(); } else if c { y(); } else { z(); }
    while b { x(); }
    while let Some(v) = a { x(); }
    for i in 0..3 { x(); }
    loop { break; }
    let Some(v) = a else { return 0 };
    if let Some(w) = a && b { x(); }
    let t = b && c || b;
    match a { Some(0) => 1, Some(n) if n > 9 => 2, _ => 3 }
}
";
    // 1 + if + else if + while + while let + for + loop + let-else + if let
    // + its && + && + || + two arms after the first + a guard = 15
    assert_eq!(complexity(text), of(&[("route", 15)]));
}

#[test]
fn the_try_operator_else_closure_pipes_or_patterns_and_bit_operators_are_not_decisions() {
    let text = r"
fn quiet(a: Result<u8, E>, m: u8) -> Result<u8, E> {
    let v = a?;
    let f = || v;
    let g = |x: u8| x | m & 1;
    let one = match m { 0 | 1 => 1 };
    let ok = matches!(m, 0 | 1 if m > 0);
    Ok(f() ^ g(v))
}
";
    // `||` without operands is a closure with no parameters, not an operator.
    assert_eq!(complexity(text), of(&[("<anonymous>", 1), ("quiet", 1)]));
}

#[test]
fn a_nested_if_inside_a_closure_is_measured_in_the_closure() {
    let text = r"
impl Store {
    fn load(&self, xs: &[u8]) -> Vec<u8> {
        if xs.is_empty() { return Vec::new(); }
        xs.iter().map(|x| { if *x > 1 { if *x > 2 { 2 } else { 1 } } else { 0 } }).collect()
    }
}
";
    assert_eq!(complexity(text), of(&[("<anonymous>", 3), ("Store::load", 2)]));
    assert_eq!(nesting(text), of(&[("<anonymous>", 2), ("Store::load", 1)]));
}

#[test]
fn every_control_block_nests_and_an_else_if_chain_is_one_level() {
    let deep = r"
fn deep(a: Option<u8>, b: bool) {
    for i in 0..3 {
        while b {
            loop {
                match a {
                    Some(v) => if b { x(); },
                    None => {}
                }
            }
        }
    }
}
";
    assert_eq!(nesting(deep), of(&[("deep", 5)]));
    let flat = r"
fn flat(a: u8) {
    if a == 0 { x(); } else if a == 1 { y(); } else if a == 2 { z(); } else { w(); }
}
";
    assert_eq!(nesting(flat), of(&[("flat", 1)]));
}

#[test]
fn what_a_let_else_diverges_with_nests_and_the_let_itself_does_not() {
    let text = r"
fn guard(a: Option<u8>, b: bool) -> u8 {
    let Some(v) = a else {
        if b { return 1; }
        return 0;
    };
    let w = v + 1;
    w
}
";
    assert_eq!(nesting(text), of(&[("guard", 2)]));
    assert_eq!(nesting("fn plain(a: u8) -> u8 {\n    let w = a + 1;\n    w\n}\n"), of(&[]));
}

#[test]
fn a_condition_counts_its_operators_in_an_if_a_while_a_let_chain_and_a_guard() {
    let text = r"
fn gate(a: bool, b: bool, c: bool, o: Option<u8>) {
    if a && b || c { x(); }
    while a || b { x(); }
    if let Some(v) = o && a && b { x(); }
    match o { Some(n) if a && n > 1 => x(), _ => {} }
    let t = a && b && c && a;
}
";
    assert_eq!(
        conditions(text),
        vec![
            ("a && b || c".to_owned(), 2),
            ("a && n > 1".to_owned(), 1),
            ("a || b".to_owned(), 1),
            ("let Some(v) = o && a && b".to_owned(), 2),
        ]
    );
}

#[test]
fn todo_unimplemented_and_a_not_implemented_panic_are_stubs() {
    let text = r#"
fn a() -> u8 { todo!() }
fn b() -> u8 { unimplemented!("for {}", 1) }
fn c() -> u8 { std::todo!() }
fn d() -> u8 { panic!("not implemented yet") }
fn e() -> u8 { panic!("TODO: the parser") }
"#;
    assert_eq!(
        stubs(text),
        [
            "todo!()",
            "unimplemented!(\"for {}\", 1)",
            "std::todo!()",
            "panic!(\"not implemented yet\")",
            "panic!(\"TODO: the parser\")",
        ]
    );
}

#[test]
fn the_same_words_in_a_string_a_comment_or_another_panic_are_not_stubs() {
    let text = r#"
// todo!() once the cache lands
/// unimplemented!() is what the caller sees
fn a() -> &'static str { "todo!()" }
fn b(x: u8) -> u8 { if x > 9 { panic!("input {x} is not implemented by the device") } x }
fn c() -> u8 { unreachable!() }
fn d() -> u8 { todo() }
fn e() { panic!("{}", "not implemented") }
"#;
    assert!(stubs(text).is_empty(), "{:?}", stubs(text));
}
