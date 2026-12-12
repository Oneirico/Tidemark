//! From a changed file to the test files that reach it (ADR-0006 §2.3):
//! breadth first over the importers, to any depth, stopping only at a test.
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

use super::graph::Edges;

/// Importer lists: file → the files that import it.
pub(super) fn reversed(edges: &Edges) -> Edges {
    let mut out = Edges::new();
    for (from, tos) in edges {
        for to in tos {
            out.entry(to.clone()).or_default().insert(from.clone());
        }
    }
    out
}

/// Every test that reaches `changed`, with the shortest import path from the
/// test to it. Importers are visited in path order, so of two shortest paths
/// the map always names the same one.
pub(super) fn tests_reaching(
    importers: &Edges,
    changed: &str,
    is_test: &dyn Fn(&str) -> bool,
) -> BTreeMap<String, Vec<String>> {
    let mut found = BTreeMap::new();
    if is_test(changed) {
        found.insert(changed.to_owned(), vec![changed.to_owned()]);
        return found;
    }
    let mut parent: HashMap<&str, &str> = HashMap::new();
    let mut seen: BTreeSet<&str> = BTreeSet::from([changed]);
    let mut queue: VecDeque<&str> = VecDeque::from([changed]);
    while let Some(at) = queue.pop_front() {
        for next in importers.get(at).into_iter().flatten() {
            if !seen.insert(next) {
                continue;
            }
            parent.insert(next, at);
            if is_test(next) {
                found.insert(next.clone(), path_from(next, &parent));
            } else {
                queue.push_back(next);
            }
        }
    }
    found
}

/// From `test` down the parents to the changed file the walk began at.
fn path_from(test: &str, parent: &HashMap<&str, &str>) -> Vec<String> {
    let mut path = vec![test.to_owned()];
    let mut at = test;
    while let Some(next) = parent.get(at) {
        path.push((*next).to_owned());
        at = next;
    }
    path
}
