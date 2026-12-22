//! Part of the `modules` capability (see modules.rs): which third-party
//! package an import names, so `dependencies` (#33) can ask whether a
//! manifest declares it. Read from the target as written: the standard
//! library, a relative path, a URL or a scheme names none. Which manifest
//! declares a package is the check's to read; the pack only says which kind.
//! `modules::packages_of` reads a file's.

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
    /// `go.mod`.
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

#[cfg(test)]
mod tests;
