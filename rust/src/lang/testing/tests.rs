use std::time::Duration;

use super::*;
use crate::lang::{BASH, JAVASCRIPT, JULIA, PYTHON, compile, packs, parse};

#[test]
fn every_query_compiles_on_every_grammar_of_its_pack() {
    for pack in packs() {
        let Some(cap) = pack.caps.testing else { continue };
        let mut queries = vec![cap.equality, cap.golden.missing, cap.golden.write, cap.sleeps, cap.snapshots];
        queries.extend(cap.asserts.map(|a| a.query));
        queries.extend(cap.mocks.iter().flat_map(|m| [m.calls, m.bindings]));
        queries.extend(cap.hollow.and_then(|h| h.always).iter().flat_map(|a| [a.conditions, a.rebinds]));
        queries.extend(cap.hollow.iter().flat_map(|h| h.names));
        queries.extend(cap.hollow.and_then(|h| h.adrift));
        for ext in pack.extensions {
            for q in &queries {
                if let Err(e) = compile(pack, &format!("a{ext}"), q) {
                    panic!("{}: {e}\n{q}", pack.id);
                }
            }
        }
        let mocks = cap.mocks.iter().flat_map(|m| {
            let spies = m.spies.iter().flat_map(|s| [s.callee, s.replaces]);
            [m.callee, m.on_mock, m.restores].into_iter().chain(spies).chain(m.wraps)
        });
        for re in cap.asserts.iter().flat_map(|a| [a.callee, a.trivial]).chain(mocks) {
            assert!(regex::Regex::new(re).is_ok(), "{}: {re}", pack.id);
        }
    }
}

#[test]
fn every_pack_has_tests() {
    for pack in [&BASH, &JAVASCRIPT, &PYTHON, &JULIA] {
        assert!(pack.caps.testing.is_some(), "{}", pack.id);
    }
}

fn tree(pack: &Pack, path: &str, text: &str) -> Tree {
    let parsed = parse(pack, path, text, Duration::from_secs(5));
    assert!(parsed.issues.is_empty(), "{path}: {:?}", parsed.issues);
    parsed.tree.unwrap()
}

#[test]
fn a_chain_runs_from_its_head_to_its_last_call() {
    let text = "expect(x).not.toBe(y);\n";
    let t = tree(&JAVASCRIPT, "a.js", text);
    let head = t.root_node().descendant_for_byte_range(0, 6).unwrap();
    assert_eq!(head.kind(), "identifier");
    let call = head.parent().unwrap();
    assert_eq!(crate::lang::text_of(&chain_of(call), text), "expect(x).not.toBe(y)");
    // An argument is not part of the chain it is passed to.
    let x = t.root_node().descendant_for_byte_range(7, 8).unwrap();
    assert_eq!(chain_of(x).id(), x.id());
}

fn node_at<'t>(t: &'t Tree, text: &str, needle: &str) -> Node<'t> {
    let at = text.find(needle).unwrap();
    let mut n = t.root_node().descendant_for_byte_range(at, at + needle.len()).unwrap();
    while crate::lang::text_of(&n, text) != needle {
        n = n.parent().unwrap();
    }
    n
}

#[test]
fn a_write_is_guarded_by_its_if_but_not_by_its_else_or_a_later_line() {
    let text = "if (!a(P)) { w(P); } else { e(P); }\nafter(P);\n";
    let t = tree(&JAVASCRIPT, "a.js", text);
    let check = node_at(&t, text, "!a(P)");
    assert!(guarded_write(&check, &node_at(&t, text, "w(P)")));
    assert!(!guarded_write(&check, &node_at(&t, text, "e(P)")));
    assert!(!guarded_write(&check, &node_at(&t, text, "after(P)")));
    assert!(!guarded_write(&check, &node_at(&t, text, "a(P)")));
}
