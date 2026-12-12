//! Which package a Julia `using` or `import` names (see ../packages.rs).
use crate::lang::packages::{Packages, Registry};

pub(in crate::lang) static PACKAGES: Packages = Packages {
    registry: Registry::Julia,
    names,
    local_names: false,
    // A module the file defines may be named without its leading dot.
    local: Some("(module_definition name: (identifier) @bound)"),
};

/// `Base`, `Core`, `Main` and the standard libraries shipped with Julia.
const STANDARD: &[&str] = &[
    "Base",
    "Core",
    "Main",
    "ArgTools",
    "Artifacts",
    "Base64",
    "CRC32c",
    "Dates",
    "DelimitedFiles",
    "Distributed",
    "Downloads",
    "FileWatching",
    "Future",
    "InteractiveUtils",
    "JuliaSyntaxHighlighting",
    "LazyArtifacts",
    "LibCURL",
    "LibGit2",
    "Libdl",
    "LinearAlgebra",
    "Logging",
    "Markdown",
    "Mmap",
    "NetworkOptions",
    "Pkg",
    "Printf",
    "Profile",
    "REPL",
    "Random",
    "SHA",
    "Serialization",
    "SharedArrays",
    "Sockets",
    "SparseArrays",
    "Statistics",
    "StyledStrings",
    "SuiteSparse",
    "TOML",
    "Tar",
    "Test",
    "UUIDs",
    "Unicode",
];

/// `Foo.Bar` is `Foo`'s. `..Sub` is the repository's own module; an
/// `include("x.jl")` is a file.
fn names(target: &str) -> Vec<String> {
    if target.starts_with('.') || target.contains(['/', '"']) || target.ends_with(".jl") {
        return Vec::new();
    }
    let head = target.split('.').next().unwrap_or_default();
    let ident = head.starts_with(|c: char| c.is_alphabetic() || c == '_');
    if !ident || STANDARD.contains(&head) {
        return Vec::new();
    }
    vec![head.to_owned()]
}
