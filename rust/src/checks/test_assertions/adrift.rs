//! Calls of a file's own async functions that nothing waits for (#225). One
//! that asserts cannot fail the test it is in.
use std::collections::HashSet;

use tree_sitter::{Node, Tree};

use super::SourceFile;
use crate::lang::{captures, text_of};

/// Every such call, by node id. A name the file also gives to something else
/// is left alone: which of them is meant is not read.
pub(super) fn adrift(file: &SourceFile, tree: &Tree) -> HashSet<usize> {
    let Some(query) = file.pack.caps.testing.and_then(|c| c.hollow).and_then(|h| h.adrift) else {
        return HashSet::new();
    };
    let found = captures(file.pack, &file.rel, tree, &file.text, query);
    let all = |what: &str| -> Vec<Node> { found.iter().filter_map(|m| m.get(what)).collect() };
    let ids = |what: &str| -> HashSet<usize> { all(what).iter().map(Node::id).collect() };
    let (functions, told) = (ids("async"), ids("told"));
    let named = |nodes: Vec<Node>| -> HashSet<&str> { nodes.iter().map(|n| text_of(n, &file.text)).collect() };
    let mut others = named(all("other"));
    others.extend(named(all("bound").into_iter().filter(|n| !functions.contains(&n.id())).collect()));
    let names = named(all("async"));
    found
        .iter()
        .filter_map(|m| Some((text_of(&m.get("name")?, &file.text), m.get("call")?.id())))
        .filter(|(name, id)| names.contains(name) && !others.contains(name) && !told.contains(id))
        .map(|(_, id)| id)
        .collect()
}
