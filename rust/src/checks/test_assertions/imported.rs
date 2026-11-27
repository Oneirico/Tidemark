//! Helpers a test file imports (#114): `holds` in `tests/helpers.py`, used
//! as `from helpers import holds`, asserts on the test's behalf as surely as
//! one defined beside the test. Each import is resolved through the
//! `modules` capability to a file of the run, and that file's asserting
//! functions — directly, through each other, or through what it imports in
//! turn — are what the test file may call. A name merely matching one in
//! some other file is not enough: the module must be imported.
use std::collections::{BTreeMap, HashMap, HashSet};

use regex::Regex;

use super::{Rules, Site, local_functions, own_helpers, sites};
use crate::checks::context::SourceFile;
use crate::checks::parallel;
use crate::lang::Span;
use crate::lang::modules::{dirname, imports_of, join};

/// Per test file, the helper names its imports bring in.
#[derive(Default)]
pub struct Imported {
    by_file: HashMap<String, HashSet<String>>,
}

/// One file read for its helpers: what it imports, its calls, its functions.
struct Read<'f> {
    file: &'f SourceFile,
    imports: Vec<String>,
}

impl Imported {
    /// Read from `files`: the test files, and every file they reach by import.
    pub fn of(files: &[&SourceFile], configured: &[Regex], workers: usize) -> Imported {
        let ids: BTreeMap<String, &SourceFile> =
            files.iter().filter_map(|f| Some((f.pack.caps.modules?.module_id?(&f.rel), *f))).collect();
        let by_rel: HashMap<&str, &SourceFile> = files.iter().map(|f| (f.rel.as_str(), *f)).collect();
        // Only what tests reach is read: a runtime file no test imports has no say.
        let mut reached: BTreeMap<&str, Read> = BTreeMap::new();
        let mut next: Vec<&SourceFile> = files.iter().filter(|f| f.is_test).copied().collect();
        while !next.is_empty() {
            let todo: Vec<&SourceFile> = next.drain(..).filter(|f| !reached.contains_key(f.rel.as_str())).collect();
            let found = parallel::map(&todo, 16, workers, |f| targets(f, &ids));
            for (file, imports) in todo.into_iter().zip(found) {
                if reached.contains_key(file.rel.as_str()) {
                    continue;
                }
                next.extend(imports.iter().filter_map(|rel| by_rel.get(rel.as_str())).copied());
                reached.insert(&file.rel, Read { file, imports });
            }
        }
        let asserting = asserting(&reached, configured, workers);
        let by_file = reached
            .values()
            .filter(|r| r.file.is_test)
            .map(|r| (r.file.rel.clone(), brought(r, &asserting)))
            .filter(|(_, names)| !names.is_empty())
            .collect();
        Imported { by_file }
    }

    /// The helper names `rel`'s imports bring in.
    pub fn of_file(&self, rel: &str) -> HashSet<String> {
        self.by_file.get(rel).cloned().unwrap_or_default()
    }
}

/// The names asserting in what `read` imports.
fn brought(read: &Read, asserting: &HashMap<String, HashSet<String>>) -> HashSet<String> {
    read.imports.iter().filter_map(|rel| asserting.get(rel)).flatten().cloned().collect()
}

/// Per file reached, its functions that assert: each pass lets a file see
/// what its imports were found to assert in the last, until nothing changes.
/// Names only grow, and there are finitely many: it ends.
fn asserting(reached: &BTreeMap<&str, Read>, configured: &[Regex], workers: usize) -> HashMap<String, HashSet<String>> {
    type Local<'t> = (Vec<Site<'t>>, Vec<(String, Span)>);
    let reads: Vec<&Read> = reached.values().collect();
    let local: Vec<Option<Local>> = parallel::map(&reads, 16, workers, |r| {
        let asserts = r.file.pack.caps.testing?.asserts?;
        let tree = r.file.parsed().tree.as_ref()?;
        Some((sites(r.file, tree, asserts), local_functions(r.file, tree)))
    });
    let mut found: HashMap<String, HashSet<String>> = HashMap::new();
    loop {
        let mut changed = false;
        for (read, local) in reads.iter().zip(&local) {
            let (Some((sites, functions)), Some(asserts)) =
                (local, read.file.pack.caps.testing.and_then(|t| t.asserts))
            else {
                continue;
            };
            let Ok(callee) = Regex::new(asserts.callee) else { continue };
            let rules = Rules { callee, configured, helpers: brought(read, &found) };
            let names = own_helpers(functions, sites, rules);
            let known = found.entry(read.file.rel.clone()).or_default();
            if names.len() > known.len() {
                *known = names;
                changed = true;
            }
        }
        if !changed {
            return found;
        }
    }
}

/// The files of the run `file` imports.
fn targets(file: &SourceFile, ids: &BTreeMap<String, &SourceFile>) -> Vec<String> {
    let (Some(cap), Some(tree)) = (file.pack.caps.modules, file.parsed().tree.as_ref()) else { return Vec::new() };
    let mut out = Vec::new();
    for import in imports_of(file.pack, &file.rel, tree, &file.text) {
        let id = match (cap.relative)(&import.target, &file.rel) {
            Some(id) => ids.contains_key(&id).then_some(id),
            None => (cap.rooted)(&import.target).and_then(|tail| rooted(&tail, &file.rel, ids)),
        };
        if let Some(target) = id.and_then(|id| ids.get(&id)).filter(|t| t.rel != file.rel) {
            out.push(target.rel.clone());
        }
    }
    out
}

/// An absolute import's module: beside the importing file (where pytest puts
/// a test's directory on the path), at the root, or else the file whose path
/// ends with it that shares the most of the importer's directory.
fn rooted(tail: &str, from: &str, ids: &BTreeMap<String, &SourceFile>) -> Option<String> {
    let beside = join(dirname(from), tail);
    if ids.contains_key(&beside) {
        return Some(beside);
    }
    if ids.contains_key(tail) {
        return Some(tail.to_owned());
    }
    let suffix = format!("/{tail}");
    let shared = |id: &str| id.bytes().zip(from.bytes()).take_while(|(a, b)| a == b).count();
    ids.keys().filter(|id| id.ends_with(&suffix)).max_by_key(|id| shared(id)).cloned()
}
