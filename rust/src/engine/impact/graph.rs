//! The import graph of the whole tree, for the change map (ADR-0006 §2.2):
//! every file a pack names a module for, tests included, and every import
//! whatever it binds. Unlike `cycles`, a bare import is resolved through the
//! manifests' mounts and the config's roots.
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use super::Unresolved;
use crate::checks::context::SourceFile;
use crate::checks::parallel;
use crate::lang::modules::{Modules, dirname, imports_of};
use crate::lang::mounts::{Mount, mounted};
use crate::lang::packs;

/// File → the files it imports.
pub(super) type Edges = BTreeMap<String, BTreeSet<String>>;

/// Where an import's target may be found.
pub(super) struct Index<'a> {
    /// Module id → the files that are it (`a.ts` and `a/index.ts`).
    by_id: HashMap<String, Vec<&'a SourceFile>>,
    /// Every folder above a module, for "is this package ours".
    dirs: HashSet<String>,
    /// Manifest file name → its mounts, then the config's roots.
    mounts: HashMap<&'static str, Vec<Mount>>,
    /// Every file of the tree: what a relative import of a file no pack
    /// reads (`./data.json`, `./page.css`) lands on.
    tree: HashSet<&'a str>,
}

/// Whether the map can follow `f`'s imports: its pack names a module for it.
/// A file without (Julia, Bash, Rust) is a node no import reaches.
pub(super) fn mapped(f: &SourceFile) -> bool {
    module_cap(f).is_some()
}

fn module_cap(f: &SourceFile) -> Option<&'static Modules> {
    f.pack.caps.modules.filter(|m| m.module_id.is_some())
}

impl<'a> Index<'a> {
    pub(super) fn new(
        files: &'a [SourceFile],
        tree: &'a [String],
        manifests: &[(String, String)],
        roots: &[String],
    ) -> Index<'a> {
        let mut by_id: HashMap<String, Vec<&SourceFile>> = HashMap::new();
        let mut dirs = HashSet::new();
        for f in files {
            let Some(id) = module_cap(f).and_then(|m| m.module_id).map(|id| id(&f.rel)) else { continue };
            let mut dir = dirname(&id);
            while !dir.is_empty() && dirs.insert(dir.to_owned()) {
                dir = dirname(dir);
            }
            by_id.entry(id).or_default().push(f);
        }
        let mounts = mounts(manifests, roots);
        let tree = tree.iter().map(String::as_str).collect();
        Index { by_id, dirs, mounts, tree }
    }

    /// The files of module `id` that `from`'s language can import.
    fn files(&self, from: &SourceFile, id: &str) -> Vec<String> {
        let same = |f: &&&SourceFile| match (module_cap(f), module_cap(from)) {
            (Some(a), Some(b)) => std::ptr::eq(a, b),
            _ => false,
        };
        self.by_id.get(id).into_iter().flatten().filter(same).map(|f| f.rel.clone()).collect()
    }

    /// The files `target`, imported from `from`, names: None where it names
    /// no file of the repository (a third-party package), empty where it
    /// should and none is found.
    fn resolve(&self, from: &SourceFile, cap: &Modules, target: &str) -> Option<BTreeSet<String>> {
        let id = cap.module_id?;
        if let Some(path) = (cap.relative)(target, &from.rel) {
            return Some(self.relative(from, path));
        }
        let manifest = cap.manifest?;
        let spec = (manifest.bare)(target)?;
        let mut out = BTreeSet::new();
        let mut ours = false;
        for mount in self.mounts.get(manifest.file).into_iter().flatten() {
            let Some(paths) = mounted(mount, &spec) else { continue };
            ours = ours || !mount.name.is_empty() || self.under(mount, &spec, id);
            if let Some(found) = paths.iter().map(|p| self.files(from, &id(p))).find(|v| !v.is_empty()) {
                out.extend(found);
            }
        }
        (ours || !out.is_empty()).then_some(out)
    }

    /// The files a relative import's `path` names. A path whose extension no
    /// pack strips is a file's own path: a test importing `./data.json`
    /// breaks when it changes.
    fn relative(&self, from: &SourceFile, path: String) -> BTreeSet<String> {
        let mut found: BTreeSet<String> = self.files(from, &path).into_iter().collect();
        if found.is_empty() && self.tree.contains(path.as_str()) {
            found.insert(path);
        }
        found
    }

    /// Whether the first part of `spec` is a package under the root `mount`:
    /// then the rest should be there too.
    fn under(&self, mount: &Mount, spec: &str, id: fn(&str) -> String) -> bool {
        let first = spec.split('/').next().unwrap_or(spec);
        let paths = mounted(mount, first).unwrap_or_default();
        paths.iter().any(|p| self.dirs.contains(p.as_str()) || self.by_id.contains_key(&id(p)))
    }
}

/// Per manifest a pack reads, by its file name: what each such file in the
/// tree mounts, then the config's roots.
fn mounts(manifests: &[(String, String)], roots: &[String]) -> HashMap<&'static str, Vec<Mount>> {
    let mut out: HashMap<&'static str, Vec<Mount>> = HashMap::new();
    for manifest in packs().iter().filter_map(|p| p.caps.modules?.manifest) {
        let named = manifests.iter().filter(|(path, _)| path.rsplit('/').next() == Some(manifest.file));
        let mut list: Vec<Mount> = named.flat_map(|(path, text)| (manifest.read)(path, text)).collect();
        list.extend(roots.iter().map(|r| Mount::root(r.trim_end_matches('/'))));
        out.entry(manifest.file).or_insert(list);
    }
    out
}

/// Each file's imports resolved: its edges, and what it could not follow.
fn edges_of(index: &Index, f: &SourceFile) -> (BTreeSet<String>, Vec<Unresolved>) {
    let mut out = BTreeSet::new();
    let mut blind = Vec::new();
    let (Some(cap), Some(tree)) = (module_cap(f), f.parsed().tree.as_ref()) else { return (out, blind) };
    for import in imports_of(f.pack, &f.rel, tree, &f.text) {
        // `from . import data` imports the module `data` where there is one,
        // as `cycles` reads it (#120); a name no module is comes from the package.
        let subs: Vec<BTreeSet<String>> = import
            .submodules
            .iter()
            .filter_map(|s| index.resolve(f, cap, s))
            .filter(|found| !found.is_empty())
            .collect();
        let whole = subs.len() < import.submodules.len() || subs.is_empty();
        out.extend(subs.into_iter().flatten());
        if !whole {
            continue;
        }
        match index.resolve(f, cap, &import.target) {
            Some(found) if found.is_empty() => {
                blind.push(Unresolved { file: f.rel.clone(), line: import.line + 1, target: import.target });
            }
            Some(found) => out.extend(found),
            None => {}
        }
    }
    out.remove(&f.rel);
    (out, blind)
}

/// The graph over `files`, read on `workers` threads, and every unresolved
/// import, sorted.
pub(super) fn graph(index: &Index, files: &[SourceFile], workers: usize) -> (Edges, Vec<Unresolved>) {
    let found = parallel::map(files, 16, workers, |f| edges_of(index, f));
    let mut edges = Edges::new();
    let mut blind = Vec::new();
    for (f, (out, unresolved)) in files.iter().zip(found) {
        edges.insert(f.rel.clone(), out);
        blind.extend(unresolved);
    }
    blind.sort_by(|a, b| (&a.file, a.line, &a.target).cmp(&(&b.file, b.line, &b.target)));
    blind.dedup();
    (edges, blind)
}
