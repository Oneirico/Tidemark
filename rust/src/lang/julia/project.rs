//! A Julia package's `Project.toml`, read for where `using Pkg` lands
//! (ADR-0006 §2.2, #94): a package named `Pkg` is the file `src/Pkg.jl`
//! beside it, which `include`s the rest. A submodule (`using Pkg.Sub`) is
//! defined somewhere in that file's includes, so it lands on the same file.
//! Read line by line: only `name` matters.
use crate::lang::modules::{dirname, join};
use crate::lang::mounts::{Manifest, Mount};
use crate::lang::text::quoted;

pub(in crate::lang) static MANIFEST: Manifest = Manifest { file: "Project.toml", read, bare, aliases: None };

/// `Pkg.Sub` is `Pkg/Sub`; `.Sub`, a file and a quoted path are not bare.
fn bare(target: &str) -> Option<String> {
    let path = target.starts_with('.') || target.contains(['/', '"']) || target.ends_with(".jl");
    (!path && !target.is_empty()).then(|| target.replace('.', "/"))
}

fn read(path: &str, text: &str) -> Vec<Mount> {
    let Some(name) = name(text) else { return Vec::new() };
    let file = join(dirname(path), &format!("src/{name}"));
    let map = vec![(".".to_owned(), vec![file.clone()]), ("./*".to_owned(), vec![file])];
    vec![Mount { name, map }]
}

/// The top-level `name = "…"`, before any `[table]`.
fn name(text: &str) -> Option<String> {
    for line in text.lines().map(|l| l.split('#').next().unwrap_or(l).trim()) {
        if line.starts_with('[') {
            return None;
        }
        if let Some((key, value)) = line.split_once('=')
            && key.trim() == "name"
        {
            return quoted(value).into_iter().next().filter(|n| !n.is_empty());
        }
    }
    None
}
