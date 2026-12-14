//! Which calls walk a directory tree (#116, #137): a walk primitive, a
//! function of the test file that walks (`function sources(d) { return
//! readdirSync(d)… }`), or one it imports from a sibling helper.
use std::collections::{HashMap, HashSet};

use tree_sitter::{Node, Tree};

use crate::checks::context::SourceFile;
use crate::lang::functions::{ANONYMOUS, functions_of};
use crate::lang::gates::{Gates, descendants, dirname, join};
use crate::lang::{captures, text_of};

// A read under one of these walks a tree: the files it reads are the ones
// the walk finds, so a literal beside it names a file left out (#116).
const WALKS: &[&str] = &[
    "readdir",
    "readdirSync",
    "glob",
    "globSync",
    "rglob",
    "iterdir",
    "listdir",
    "scandir",
    "walk",
    "walkdir",
    "Walk",
    "WalkDir",
    "Glob",
    "ReadDir",
];

/// Whether `node` calls a walk primitive or one of `walkers`.
pub(super) fn walks(gates: &Gates, node: Node, text: &str, walkers: &HashSet<String>) -> bool {
    descendants(node).into_iter().any(|n| {
        (gates.callee)(n, text).is_some_and(|c| WALKS.contains(&c.name) || (!c.qualified && walkers.contains(c.name)))
    })
}

/// The names that walk a tree when `file` calls them: its own functions that
/// do, and those it imports from a file of the run that defines one.
pub(super) fn walkers(file: &SourceFile, by_rel: &HashMap<&str, &SourceFile>) -> HashSet<String> {
    let Some(gates) = file.pack.caps.gates else { return HashSet::new() };
    let Some(tree) = file.parsed().tree.as_ref() else { return HashSet::new() };
    let mut out = own(file, gates, tree);
    out.extend(imported(file, gates, tree, by_rel));
    out
}

/// The functions `file` defines that walk, directly or through another of them.
fn own(file: &SourceFile, gates: &Gates, tree: &Tree) -> HashSet<String> {
    let fns: Vec<(String, Node)> = functions_of(file.pack, tree, &file.text)
        .into_iter()
        .filter(|f| f.name != ANONYMOUS)
        .filter_map(|f| Some((f.name, tree.root_node().descendant_for_byte_range(f.span.start_byte, f.span.end_byte)?)))
        .collect();
    let mut out = HashSet::new();
    // A walker found late can make an earlier function one: a few passes settle it.
    for _ in 0..3 {
        let before = out.len();
        for (name, node) in &fns {
            if !out.contains(name) && walks(gates, *node, &file.text, &out) {
                out.insert(name.clone());
            }
        }
        if out.len() == before {
            break;
        }
    }
    out
}

/// The names `file` imports, as bound, that walk in the module they come from:
/// a relative module, or a bare one beside the test (`from helpers import …`).
fn imported(file: &SourceFile, gates: &Gates, tree: &Tree, by_rel: &HashMap<&str, &SourceFile>) -> HashSet<String> {
    let Some(imports) = gates.imports else { return HashSet::new() };
    let text = &file.text;
    let mut out = HashSet::new();
    for m in captures(file.pack, &file.rel, tree, text, imports.query) {
        let (Some(module), Some(name)) = (m.get("module"), m.get("name")) else { continue };
        let spec = text_of(&module, text);
        let id = (imports.relative)(spec, &file.rel).unwrap_or_else(|| join(dirname(&file.rel), &(imports.tail)(spec)));
        let Some(helper) = module_file(&id, imports.index, by_rel) else { continue };
        let Some(helper_tree) = helper.parsed().tree.as_ref() else { continue };
        let Some(helper_gates) = helper.pack.caps.gates else { continue };
        if own(helper, helper_gates, helper_tree).contains(text_of(&name, text)) {
            let bound = m.get("alias").unwrap_or(name);
            out.insert(text_of(&bound, text).to_owned());
        }
    }
    out
}

/// The file of the run a module id (a path without extension) names.
fn module_file<'a>(id: &str, index: &str, by_rel: &HashMap<&str, &'a SourceFile>) -> Option<&'a SourceFile> {
    let as_index = format!("{id}/{index}");
    let mut found: Vec<&'a SourceFile> = by_rel
        .values()
        .copied()
        .filter(|f| {
            let bare = f.pack.extensions.iter().find_map(|e| f.rel.strip_suffix(*e)).unwrap_or(&f.rel);
            bare == id || bare == as_index
        })
        .collect();
    // Stable when two extensions share a stem.
    found.sort_by(|a, b| a.rel.cmp(&b.rel));
    found.into_iter().next()
}
