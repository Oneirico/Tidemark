//! Part of the `modules` capability (see modules.rs): which third-party
//! package an import names, so `dependencies` (#33) can ask whether a
//! manifest declares it. Read from the target as written: the standard
//! library, a relative path, a URL or a scheme names none. Which manifest
//! declares a package is the check's to read; the pack only says which kind.
use std::collections::BTreeSet;

use tree_sitter::Tree;

use super::modules::imports_of;
use super::{Pack, Span, captures, text_of};

/// The kind of manifest that declares a language's packages.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Registry {
    /// `package.json`.
    Npm,
    /// `pyproject.toml`, `requirements*.txt`.
    Python,
    /// `Cargo.toml`.
    Cargo,
    /// Julia's `Project.toml`.
    Julia,
    /// `go.mod`. No pack names it yet: read for `new-dependency` and
    /// `near-miss`, which need no import.
    Go,
}

pub struct Packages {
    pub registry: Registry,
    /// The package an import's target names, as the code writes it, then
    /// the other names a manifest may declare it by (`yaml` is `PyYAML`'s,
    /// `node` is `@types/node`'s); one ending in `-*` is any name it
    /// starts (`livekit-*`). Empty where it names no third-party package.
    pub names: fn(&str) -> Vec<String>,
    /// Whether a bare target may be a module of the repository named by its
    /// file or folder (Python's `import pkg` of `pkg/`; a Rust path through
    /// `use super::*`): then such a name is the repository's own.
    pub local_names: bool,
    /// A query over a file, or None: `@bound` a name the file binds itself,
    /// which a target may start with instead of a package's (Rust's `mod x;`,
    /// `use a::x`); `@guarded` code whose failed import is handled
    /// (`try: import x` / `except ImportError:`), an optional dependency.
    pub local: Option<&'static str>,
}

/// An import of a third-party package.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackageImport {
    /// As written: `lodash/fp`, `yaml.constructor`.
    pub target: String,
    /// As `Packages::names` gives them: the first is the package as written.
    pub names: Vec<String>,
    /// 0-based: the first line of the import.
    pub line: usize,
}

/// Every import in `tree` of a third-party package, in source order; none
/// for a language whose pack does not say what a package is.
pub fn packages_of(pack: &Pack, path: &str, tree: &Tree, text: &str) -> Vec<PackageImport> {
    let Some(packages) = pack.caps.modules.and_then(|m| m.packages) else { return Vec::new() };
    let mut bound = BTreeSet::new();
    let mut guarded: Vec<Span> = Vec::new();
    if let Some(query) = packages.local {
        for m in captures(pack, path, tree, text, query) {
            bound.extend(m.all("bound").map(|n| text_of(&n, text).to_owned()));
            guarded.extend(m.all("guarded").map(|n| Span::of(&n)));
        }
    }
    let within = |line: usize| guarded.iter().any(|s| s.start_line <= line && line <= s.end_line);
    imports_of(pack, path, tree, text)
        .into_iter()
        .filter(|i| !within(i.line))
        .filter_map(|i| {
            let mut names = (packages.names)(&i.target);
            // `from google.cloud import storage` may be `google-cloud-storage`'s.
            for sub in &i.submodules {
                for more in (packages.names)(sub).into_iter().skip(1) {
                    if !names.contains(&more) {
                        names.push(more);
                    }
                }
            }
            let own = names.first().is_none_or(|head| bound.contains(head));
            (!own).then_some(PackageImport { target: i.target, names, line: i.line })
        })
        .collect()
}

#[cfg(test)]
mod tests;
