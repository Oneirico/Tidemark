//! `go.mod`, read for where the repository's own imports land (ADR-0006
//! §2.2), and which module an import path may belong to (`dependencies`).
//!
//! A Go import names a package by its full path, and a package is a folder:
//! `example.com/app/internal/db` is the folder `internal/db` beside the
//! `go.mod` whose `module` is `example.com/app`. Only the `module` line
//! matters here; `require` is read by `dependencies` itself, and `replace`
//! and `go.work` are not followed.
use crate::lang::modules::dirname;
use crate::lang::mounts::{Manifest, Mount};
use crate::lang::packages::{Packages, Registry};

pub(in crate::lang) static MANIFEST: Manifest = Manifest { file: "go.mod", read, bare, aliases: None };

pub(in crate::lang) static PACKAGES: Packages = Packages {
    registry: Registry::Go,
    names,
    // An import path is never a bare file or folder name.
    local_names: false,
    local: None,
};

/// A file's node: its package, which is its folder (`""` at the root). A
/// path without `.go` is a folder already, as a mount names one.
pub(in crate::lang) fn module_id(rel: &str) -> String {
    if rel.ends_with(".go") { dirname(rel).to_owned() } else { rel.to_owned() }
}

/// Every import that is not relative is matched against the module paths.
fn bare(target: &str) -> Option<String> {
    (!target.is_empty() && !target.starts_with('.')).then(|| target.to_owned())
}

fn read(path: &str, text: &str) -> Vec<Mount> {
    let Some(module) = module(text) else { return Vec::new() };
    let dir = dirname(path);
    let under = if dir.is_empty() { "*".to_owned() } else { format!("{dir}/*") };
    vec![Mount { name: module, map: vec![(".".to_owned(), vec![dir.to_owned()]), ("./*".to_owned(), vec![under])] }]
}

/// The path on the `module` line, quoted or not, comment dropped.
pub(in crate::lang) fn module(text: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let code = line.split("//").next().unwrap_or(line);
        let mut words = code.split_whitespace();
        (words.next() == Some("module")).then(|| words.next()).flatten().map(|m| m.trim_matches('"').to_owned())
    })
}

/// The module an import may come from is some prefix of its path, and
/// `go.mod` says which: `github.com/spf13/cobra/doc` is `cobra`'s. So the
/// path as written, then each shorter prefix down to the host and one more
/// segment. The standard library, and `C` for cgo, have no dot in their
/// first segment and name no module.
fn names(target: &str) -> Vec<String> {
    let parts: Vec<&str> = target.split('/').collect();
    if !parts.first().is_some_and(|host| host.contains('.')) || target.starts_with('.') {
        return Vec::new();
    }
    (2..=parts.len()).rev().filter_map(|n| parts.get(..n)).map(|p| p.join("/")).collect()
}
