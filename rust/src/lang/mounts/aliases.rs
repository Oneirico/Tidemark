//! Part of the `modules` capability (see modules.rs): bare imports a config
//! maps for the files under its folder (ADR-0006 §2.2, #66). TypeScript's
//! `paths` and `baseUrl` are the case. A manifest's mounts answer every file of
//! the tree. An alias answers only the files its nearest config governs, so
//! two modules of a monorepo can each map `@/*` to their own `src/`.
use std::collections::{BTreeMap, BTreeSet};

use crate::lang::modules::dirname;
use crate::lang::mounts::{Mount, matching, substituted};

/// Every config read, by repository path: what a reader resolves through.
pub type Texts = BTreeMap<String, String>;

/// Each governing config's path, and what it maps.
pub type Governed = Vec<(String, Vec<Alias>)>;

pub struct Aliases {
    /// Whether a file of this name is a config of the kind, or one a config
    /// may extend (`tsconfig.base.json`).
    pub named: fn(&str) -> bool,
    /// The names of a config that governs the files under its folder; in one
    /// folder the first wins.
    pub governing: &'static [&'static str],
    /// The repository paths the configs at `paths` read beside themselves
    /// (what they extend or refer to), in any order; some may not exist.
    pub refers: fn(paths: &[String], texts: &Texts) -> Vec<String>,
    /// What each governing config at `paths` maps, through what it extends.
    /// Several when the config only refers to others (a solution config):
    /// the first that has a matching pattern decides.
    pub read: fn(paths: &[&str], texts: &Texts) -> Governed,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Alias {
    pub map: Vec<Pattern>,
    /// The folder any bare target is tried under (`baseUrl`), as a root.
    pub base: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pattern {
    /// As written: `@/*`, `config`. A `*` stands for the rest of the target.
    pub key: String,
    /// The repository paths to try, in order; a `*` stands for what the
    /// key's `*` matched.
    pub paths: Vec<String>,
    /// Some target lies outside the tree (`node_modules`): a miss may be a
    /// package, not an import the repository should hold.
    pub external: bool,
}

/// What `spec` matches in `alias`: the paths to try, and whether finding
/// none means the repository lacks a file it should hold. None when no
/// pattern matches. A pattern with no fixed start (`*`) is a fallback that
/// matches every package, so a miss through it is no evidence either.
pub fn aliased(alias: &Alias, spec: &str) -> Option<(Vec<String>, bool)> {
    let (pattern, rest) = matching(&alias.map, |p| &p.key, spec)?;
    let fixed = !pattern.key.starts_with('*');
    Some((substituted(&pattern.paths, rest), fixed && !pattern.external))
}

impl Alias {
    /// `base` as a source root mount.
    pub fn root(&self) -> Option<Mount> {
        self.base.as_deref().map(Mount::root)
    }
}

/// The governing config of a file at `rel`: the nearest folder above it that
/// holds one of `names`, the first of them there. `has` says which paths are
/// configs.
pub fn nearest<'a>(rel: &str, names: &[&str], has: &dyn Fn(&str) -> Option<&'a str>) -> Option<&'a str> {
    let mut dir = dirname(rel);
    loop {
        for name in names {
            let path = if dir.is_empty() { (*name).to_owned() } else { format!("{dir}/{name}") };
            if let Some(found) = has(&path) {
                return Some(found);
            }
        }
        if dir.is_empty() {
            return None;
        }
        dir = dirname(dir);
    }
}

/// Every manifest and alias config any pack reads, from the tree's `files`,
/// with what those configs extend followed until nothing new is named.
/// `read` gives a file's text, None if it cannot be read as text. Each file
/// is read at most once.
pub fn configs(files: &[String], read: &mut dyn FnMut(&str) -> Option<String>) -> Vec<(String, String)> {
    let manifests: Vec<&crate::lang::mounts::Manifest> =
        crate::lang::packs().iter().filter_map(|p| p.caps.modules?.manifest).collect();
    let wanted = |name: &str| manifests.iter().any(|m| m.file == name || m.aliases.is_some_and(|a| (a.named)(name)));
    let in_tree: BTreeSet<&str> = files.iter().map(String::as_str).collect();
    let mut texts = Texts::new();
    let named = files.iter().filter(|rel| wanted(rel.rsplit('/').next().unwrap_or(rel))).cloned();
    let mut fresh = read_into(named, read, &mut texts);
    while !fresh.is_empty() {
        let named: BTreeSet<String> = manifests
            .iter()
            .filter_map(|m| m.aliases)
            .flat_map(|a| (a.refers)(&fresh, &texts))
            .filter(|p| in_tree.contains(p.as_str()) && !texts.contains_key(p))
            .collect();
        fresh = read_into(named.into_iter(), read, &mut texts);
    }
    texts.into_iter().collect()
}

/// Each of `paths` read into `texts`: the ones that could be.
fn read_into(
    paths: impl Iterator<Item = String>,
    read: &mut dyn FnMut(&str) -> Option<String>,
    texts: &mut Texts,
) -> Vec<String> {
    let mut out = Vec::new();
    for rel in paths {
        if let Some(text) = read(&rel) {
            texts.insert(rel.clone(), text);
            out.push(rel);
        }
    }
    out
}

#[cfg(test)]
mod tests;
