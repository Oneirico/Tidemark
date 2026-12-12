//! Which crate a Rust path names (see ../packages.rs).
use crate::lang::packages::{Packages, Registry};

pub(in crate::lang) static PACKAGES: Packages = Packages {
    registry: Registry::Cargo,
    names,
    // `use super::*` brings a parent's modules in without naming them: a
    // path through one starts with a name only the tree can tell is a module.
    local_names: true,
    local: Some(LOCAL),
};

/// The names a file binds that a path may start with: a module, an alias, a
/// module a `use` brings in (`use crate::lang::modules;`, `{self, …}`). Not
/// `use serde_json;`, whose name is the crate's.
const LOCAL: &str = r"
(mod_item name: (identifier) @bound)
(use_as_clause alias: (identifier) @bound)
(extern_crate_declaration alias: (identifier) @bound)
(use_declaration argument: (scoped_identifier name: (identifier) @bound))
(use_list (identifier) @bound)
(use_list (scoped_identifier name: (identifier) @bound))
(scoped_use_list path: (scoped_identifier name: (identifier) @bound) list: (use_list (self)))
";

/// The crates every program has without declaring them.
const BUILT_IN: &[&str] = &["std", "core", "alloc", "proc_macro", "test"];

/// A path's first segment, when it is a crate's: not `crate`, `self` or
/// `super`, nor a macro's `$crate`.
fn names(target: &str) -> Vec<String> {
    let head = target.split("::").next().unwrap_or_default();
    let ident = head.starts_with(|c: char| c.is_ascii_lowercase() || c == '_')
        && head.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if !ident || matches!(head, "crate" | "self" | "super") || BUILT_IN.contains(&head) {
        return Vec::new();
    }
    vec![head.to_owned()]
}
