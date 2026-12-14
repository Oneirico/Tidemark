//! The modules a Rust file declares in files of their own (`mod x;`), for
//! the change map (#94): not imports, since `mod` reaches nothing, but the
//! edge by which `rustc` compiles the child as part of the parent. Found as
//! `rustc` finds them, from the text alone: beside a crate root or a
//! `mod.rs`, under a folder named for any other file, inside the inline
//! `mod a { … }` blocks around the declaration, or where `#[path = "…"]`
//! says.
use tree_sitter::{Node, Tree};

use super::{crate_root, module_of};
use crate::lang::modules::{dirname, join};
use crate::lang::{RUST, captures, text_of};

/// A `mod` with no body.
const QUERY: &str = "(mod_item name: (identifier) @name !body) @mod";

/// Each module `from` declares in a file of its own, as its module id, and
/// the 0-based line of its `mod`.
pub(super) fn declares(tree: &Tree, text: &str, from: &str) -> Vec<(String, usize)> {
    let mut out = Vec::new();
    for m in captures(&RUST, from, tree, text, QUERY) {
        let (Some(item), Some(name)) = (m.get("mod"), m.get("name")) else { continue };
        let inline = inline_names(&item, text);
        let id = match path_attribute(&item, text) {
            Some(path) => module_of(&join(&join(dirname(from), &inline), &path)),
            None => join(&join(&children_of(from), &inline), text_of(&name, text)),
        };
        out.push((id, item.start_position().row));
    }
    out
}

/// The folder a file's child modules are in: its own for a crate root or a
/// `mod.rs`, else one named for it.
fn children_of(from: &str) -> String {
    if is_crate_root(from) { dirname(from).to_owned() } else { module_of(from) }
}

/// `src/lib.rs`, `src/main.rs`, `src/bin/x.rs`, `build.rs`, and a target
/// of Cargo's own folders outside `src` (`tests/it.rs`, `examples/x.rs`).
fn is_crate_root(from: &str) -> bool {
    let dir = dirname(from);
    let name = from.rsplit('/').next().unwrap_or(from);
    let folder = dir.rsplit('/').next().unwrap_or(dir);
    match crate_root(from) {
        Some(root) => (dir == root && matches!(name, "lib.rs" | "main.rs")) || (dir.strip_prefix(root) == Some("/bin")),
        None => name == "build.rs" || matches!(folder, "tests" | "examples" | "benches"),
    }
}

/// The names of the inline `mod a { … }` blocks around `item`, outermost
/// first, as a path: their children's files are under folders so named.
fn inline_names(item: &Node, text: &str) -> String {
    let mut names = Vec::new();
    let mut at = item.parent();
    while let Some(n) = at {
        if n.kind() == "mod_item"
            && let Some(name) = n.child_by_field_name("name")
        {
            names.push(text_of(&name, text));
        }
        at = n.parent();
    }
    names.reverse();
    names.join("/")
}

/// The file `#[path = "…"]` on `item` names, relative to the declaring file.
fn path_attribute(item: &Node, text: &str) -> Option<String> {
    let mut before = item.prev_sibling();
    while let Some(b) = before.filter(|b| matches!(b.kind(), "attribute_item" | "line_comment" | "block_comment")) {
        let bare: String = text_of(&b, text).chars().filter(|c| !c.is_whitespace()).collect();
        if let Some(value) = bare.strip_prefix("#[path=\"").and_then(|v| v.strip_suffix("\"]")) {
            return Some(value.to_owned());
        }
        before = b.prev_sibling();
    }
    None
}
