//! The import graph of the whole tree, for the change map (ADR-0006 §2.2):
//! every file a pack names a module for, tests included, and every import
//! whatever it binds. Unlike `cycles`, a bare import is resolved through the
//! nearest config's aliases, the manifests' mounts and the config's roots.
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use super::Unresolved;
use crate::checks::context::SourceFile;
use crate::checks::glob::matches_any;
use crate::checks::parallel;
use crate::lang::modules::{Modules, dirname, imports_of};
use crate::lang::mounts::aliases::{Alias, Texts, aliased, nearest};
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
    /// Manifest file name → each governing alias config's aliases, by path.
    aliases: HashMap<&'static str, HashMap<String, Scoped>>,
    /// Every file of the tree: what a relative import of a file no pack
    /// reads (`./data.json`, `./page.css`) lands on.
    tree: HashSet<&'a str>,
}

/// What one governing config maps (`paths`), and its source root (`baseUrl`).
struct Scoped {
    aliases: Vec<Alias>,
    root: Option<Mount>,
}

/// The files the map can say which tests reach: their pack names a module
/// for them, and no import the map could not follow, built when the code
/// runs (`source "$DIR/x.sh"`), may name them.
pub(super) fn mapped<'f>(files: &'f [SourceFile], unresolved: &[Unresolved]) -> BTreeSet<&'f str> {
    let by_rel: HashMap<&str, &SourceFile> = files.iter().map(|f| (f.rel.as_str(), f)).collect();
    let built: Vec<(&Modules, String)> = unresolved
        .iter()
        .filter_map(|u| {
            let cap = module_cap(by_rel.get(u.file.as_str())?)?;
            Some((cap, (cap.relative)(&u.target, &u.file).filter(|p| p.contains("**"))?))
        })
        .collect();
    let named = |f: &SourceFile, cap: &Modules, id: fn(&str) -> String| {
        let id = id(&f.rel);
        built.iter().any(|(c, p)| std::ptr::eq(*c, cap) && matches_any(&id, std::slice::from_ref(p)))
    };
    files
        .iter()
        .filter(|f| module_cap(f).is_some_and(|cap| cap.module_id.is_some_and(|id| !named(f, cap, id))))
        .map(|f| f.rel.as_str())
        .collect()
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
        let aliases = aliases(manifests);
        let tree = tree.iter().map(String::as_str).collect();
        Index { by_id, dirs, mounts, aliases, tree }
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
    /// should and none is found. `scoped` is `from`'s governing alias config.
    fn resolve(
        &self,
        from: &SourceFile,
        cap: &Modules,
        scoped: Option<&Scoped>,
        target: &str,
    ) -> Option<BTreeSet<String>> {
        let id = cap.module_id?;
        if let Some(path) = (cap.relative)(target, &from.rel) {
            return Some(self.relative_items(from, cap, path));
        }
        let manifest = cap.manifest?;
        let spec = (manifest.bare)(target)?;
        let mut ours = match self.through_alias(from, id, scoped, &spec) {
            Ok(found) => return Some(found),
            Err(evidence) => evidence,
        };
        let mut out = BTreeSet::new();
        let root = scoped.and_then(|s| s.root.as_ref());
        for mount in self.mounts.get(manifest.file).into_iter().flatten().chain(root) {
            let Some(paths) = mounted(mount, &spec) else { continue };
            ours = ours || !mount.name.is_empty() || self.under(mount, &spec, id);
            if let Some(found) = paths.iter().map(|p| self.files(from, &id(p))).find(|v| !v.is_empty()) {
                out.extend(found);
            }
        }
        (ours || !out.is_empty()).then_some(out)
    }

    /// What `spec` names through `from`'s aliases: the first alias with a
    /// matching pattern decides, as TypeScript tries `paths` first. On a miss,
    /// whether the repository should hold it; it falls through to `baseUrl`
    /// and packages, as it does in TypeScript.
    fn through_alias(
        &self,
        from: &SourceFile,
        id: fn(&str) -> String,
        scoped: Option<&Scoped>,
        spec: &str,
    ) -> Result<BTreeSet<String>, bool> {
        let aliases = scoped.map(|s| s.aliases.as_slice()).unwrap_or_default();
        let Some((paths, evidence)) = aliases.iter().find_map(|a| aliased(a, spec)) else { return Err(false) };
        paths.iter().map(|p| self.relative(from, id(p))).find(|v| !v.is_empty()).ok_or(evidence)
    }

    /// The files a relative import's or an alias's `path` names. A path whose
    /// extension no pack strips is a file's own path: a test importing
    /// `./data.json` breaks when it changes.
    fn relative(&self, from: &SourceFile, path: String) -> BTreeSet<String> {
        let mut found: BTreeSet<String> = self.files(from, &path).into_iter().collect();
        if found.is_empty() && self.tree.contains(path.as_str()) {
            found.insert(path);
        }
        found
    }

    /// As `relative`, and where the language's paths go on into items
    /// (`crate::a::f`), the nearest module above the path that a file is.
    /// A path the code builds when it runs (`**`) is not guessed at.
    fn relative_items(&self, from: &SourceFile, cap: &Modules, path: String) -> BTreeSet<String> {
        if path.contains("**") {
            return BTreeSet::new();
        }
        let mut found = self.relative(from, path.clone());
        let mut at = path.as_str();
        while cap.items && found.is_empty() && !at.is_empty() {
            at = dirname(at);
            found = self.files(from, at).into_iter().collect();
        }
        found
    }

    /// The governing alias config of `from`, for its language.
    fn governing(&self, from: &SourceFile, cap: &Modules) -> Option<&Scoped> {
        let manifest = cap.manifest?;
        let (aliases, configs) = (manifest.aliases?, self.aliases.get(manifest.file)?);
        let path = nearest(&from.rel, aliases.governing, &|p| configs.get_key_value(p).map(|(k, _)| k.as_str()))?;
        configs.get(path)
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

/// Per manifest whose pack reads alias configs: each governing config in the
/// tree, read once with what it extends.
fn aliases(manifests: &[(String, String)]) -> HashMap<&'static str, HashMap<String, Scoped>> {
    let texts: Texts = manifests.iter().cloned().collect();
    let mut out = HashMap::new();
    for manifest in packs().iter().filter_map(|p| p.caps.modules?.manifest) {
        let Some(kind) = manifest.aliases else { continue };
        let governing: Vec<&str> = texts
            .keys()
            .filter(|p| p.rsplit('/').next().is_some_and(|n| kind.governing.contains(&n)))
            .map(String::as_str)
            .collect();
        let read = (kind.read)(&governing, &texts).into_iter().map(|(path, aliases)| {
            let root = aliases.iter().find_map(Alias::root);
            (path, Scoped { aliases, root })
        });
        out.entry(manifest.file).or_insert_with(|| read.collect());
    }
    out
}

/// The edges `f` has without importing: to the other files of its module
/// (a Go package's folder), and to the modules it declares (Rust's `mod x;`),
/// a declared one with no file being unresolved.
fn declared(index: &Index, f: &SourceFile, cap: &Modules, tree: &tree_sitter::Tree) -> (Vec<String>, Vec<Unresolved>) {
    let mut out = cap.module_id.map(|id| index.files(f, &id(&f.rel))).unwrap_or_default();
    let mut blind = Vec::new();
    for (id, line) in cap.declares.map(|d| d(tree, &f.text, &f.rel)).unwrap_or_default() {
        let found = index.files(f, &id);
        if found.is_empty() {
            blind.push(Unresolved { file: f.rel.clone(), line: line + 1, target: id });
        }
        out.extend(found);
    }
    (out, blind)
}

/// Each file's imports resolved: its edges, and what it could not follow.
fn edges_of(index: &Index, f: &SourceFile) -> (BTreeSet<String>, Vec<Unresolved>) {
    let mut out = BTreeSet::new();
    let mut blind = Vec::new();
    let (Some(cap), Some(tree)) = (module_cap(f), f.parsed().tree.as_ref()) else { return (out, blind) };
    let scoped = index.governing(f, cap);
    let (own, undeclared) = declared(index, f, cap, tree);
    out.extend(own);
    blind.extend(undeclared);
    for import in imports_of(f.pack, &f.rel, tree, &f.text) {
        // `from . import data` imports the module `data` where there is one,
        // as `cycles` reads it (#120); a name no module is comes from the package.
        let subs: Vec<BTreeSet<String>> = import
            .submodules
            .iter()
            .filter_map(|s| index.resolve(f, cap, scoped, s))
            .filter(|found| !found.is_empty())
            .collect();
        let whole = subs.len() < import.submodules.len() || subs.is_empty();
        out.extend(subs.into_iter().flatten());
        if !whole {
            continue;
        }
        match index.resolve(f, cap, scoped, &import.target) {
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
