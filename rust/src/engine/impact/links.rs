//! What the import graph says of two files (#147): the edges the change map
//! follows, read for a pair of files instead of for a change. Of a file whose
//! imports are not followed it says so, never that there is no import.
use std::collections::{BTreeSet, HashMap};

use super::graph::{self, Edges, Index};
use crate::checks::context::SourceFile;
use crate::lang::modules::imports_of;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Link {
    /// One imports the other, or declares it (`mod x;`), or both are files of
    /// one module (a Go package).
    Import,
    /// One imports the other through this one file between them.
    Through(String),
    /// Both files' imports are followed, and neither leads to the other in
    /// one step or two.
    None,
    /// The graph cannot say: a file no pack reads or whose imports are not
    /// followed, or an import that names the other and could not be resolved.
    Unknown,
}

/// The tree the links are read from; as `super::Input`, without a change.
pub struct Tree<'a> {
    pub files: &'a [SourceFile],
    pub tree: &'a [String],
    pub manifests: &'a [(String, String)],
    pub roots: &'a [String],
    pub workers: usize,
}

/// The link of each of `pairs`, in order.
pub fn links(input: &Tree, pairs: &[(&str, &str)]) -> Vec<Link> {
    if pairs.is_empty() {
        return Vec::new();
    }
    let index = Index::new(input.files, input.tree, input.manifests, input.roots);
    let (edges, unresolved) = graph::graph(&index, input.files, input.workers);
    let mapped = graph::mapped(input.files, &unresolved);
    let by_rel: HashMap<&str, &SourceFile> = input.files.iter().map(|f| (f.rel.as_str(), f)).collect();
    let followed =
        |rel: &str| by_rel.get(rel).copied().filter(|f| mapped.contains(f.rel.as_str()) && f.parsed().tree.is_some());
    let link = |a: &str, b: &str| {
        if imports(&edges, a, b) || imports(&edges, b, a) {
            return Link::Import;
        }
        if let Some(via) = through(&edges, a, b).or_else(|| through(&edges, b, a)) {
            return Link::Through(via);
        }
        match (followed(a), followed(b)) {
            (Some(x), Some(y)) if !names(x, y) && !names(y, x) => Link::None,
            _ => Link::Unknown,
        }
    };
    pairs.iter().map(|(a, b)| link(a, b)).collect()
}

fn imports(edges: &Edges, from: &str, to: &str) -> bool {
    edges.get(from).is_some_and(|out| out.contains(to))
}

/// The first file, by path, that `from` imports and that imports `to`.
fn through(edges: &Edges, from: &str, to: &str) -> Option<String> {
    edges.get(from)?.iter().find(|via| imports(edges, via, to)).cloned()
}

/// Whether an import of `from` ends in the name of `to`'s module though the
/// graph has no edge there: a package's `util`, or `to` under a source root
/// nothing names (a Python project with no `pyproject.toml`). Which of the
/// two, the graph cannot say.
fn names(from: &SourceFile, to: &SourceFile) -> bool {
    let (Some(cap), Some(tree)) = (to.pack.caps.modules, from.parsed().tree.as_ref()) else { return false };
    if !std::ptr::eq(from.pack, to.pack) {
        return false;
    }
    let Some(id) = cap.module_id.map(|id| id(&to.rel)) else { return false };
    let Some(name) = id.rsplit('/').next().filter(|n| !n.is_empty()) else { return false };
    let targets: BTreeSet<String> = imports_of(from.pack, &from.rel, tree, &from.text)
        .into_iter()
        .flat_map(|i| i.submodules.into_iter().chain([i.target]))
        .collect();
    targets.iter().any(|t| t.rsplit(['/', '.', ':']).next() == Some(name))
}

#[cfg(test)]
mod tests;
