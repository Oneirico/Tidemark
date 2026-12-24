//! The `modules` capability for Rust (see ../modules.rs).
//!
//! An import is every path a `use` names (groups expanded, `a::{self, b}` is
//! `a` and `a::b`, `a::*` is `a`, an alias dropped), each `extern crate`, and
//! every path written out in code: `std::process::Command::new(…)` depends on
//! `std::process` as surely as a `use` does, and a layer rule that the full
//! path could dodge would be no rule. A path in code is one only when its
//! first segment names a module: `crate`, `self`, `super`, or a snake_case
//! name that is not a primitive (`Severity::High` and `u32::MAX` are not);
//! that is Rust's own naming convention, which `rustc` warns about by default.
//! Each path in code counts once per file: a later one written the same way
//! as an earlier path, or as a `use` before it, is the same dependency.
//!
//! `mod x;` declares a module, it does not reach one: not an import, but an
//! edge of the change map (`declares.rs`). Neither
//! is a visibility path (`pub(in crate::lang)`), nor an attribute's arguments
//! (`#[allow(clippy::x)]`, `#[cfg(…)]`), which name lints and predicates.
use tree_sitter::Node;

use crate::lang::modules::{Binds, Import, Modules, dirname, import_at, inside, join};
use crate::lang::{Captures, text_of};

pub(in crate::lang) static CAP: Option<&Modules> = Some(&Modules {
    query: QUERY,
    read,
    relative,
    // Only `crate`, `self` and `super` name a file; any other first segment
    // is a crate or a name brought in by a `use`, which needs resolution.
    rooted: |_| None,
    // A file is the module `rustc` makes of it: `a.rs` and `a/mod.rs` are `a`.
    module_id: Some(module_of),
    // Rust compiles a crate as one unit, so a loop is legal; between a
    // module and one nested in it (`use super::*` one way, `pub use child::x`
    // the other) it is how the language means modules to be written, and
    // `cycles` skips it (`declares`). Between siblings it is the same tangle
    // as anywhere: neither can be understood, moved or split out alone.
    cycles: true,
    items: true,
    declares: Some(declares::declares),
    local: None,
    // A char literal is one token with no node inside it, so its quotes
    // could not stay code; one character cannot hold a call, so it stays.
    strings: r"[(string_content) (escape_sequence)] @text",
    packages: Some(&super::packages::PACKAGES),
    manifest: None,
});

const QUERY: &str = r"
(use_declaration argument: [(identifier) (scoped_identifier) (crate) (self) (super) (metavariable)] @use)
(use_as_clause path: (_) @use)
(use_wildcard) @use
(use_list [(identifier) (scoped_identifier) (crate) (self) (super) (metavariable)] @use)
(extern_crate_declaration name: (identifier) @extern)
[(scoped_identifier) (scoped_type_identifier)] @path
(token_tree [(identifier) (crate) (self) (super)] @token)
";

/// The built-in types: `u32::try_from` names a type, not a module.
const PRIMITIVES: &[&str] = &[
    "bool", "char", "str", "u8", "u16", "u32", "u64", "u128", "usize", "i8", "i16", "i32", "i64", "i128", "isize",
    "f32", "f64",
];

/// Attribute namespaces of tools, not crates: `#[rustfmt::skip]`.
const TOOLS: &[&str] = &["rustfmt", "clippy", "rustdoc", "diagnostic"];

const ATTRIBUTES: &[&str] = &["attribute_item", "inner_attribute_item"];

fn read(m: &Captures, text: &str) -> Option<Import> {
    let (at, target) = if let Some(leaf) = m.get("use") {
        (leaf, use_target(&leaf, text)?)
    } else if let Some(name) = m.get("extern") {
        (name, text_of(&name, text).to_owned())
    } else {
        let at = m.get("path").or_else(|| m.get("token"))?;
        let found = inline_target(&at, text)?;
        if !first_in_file(&at, &found, text) {
            return None;
        }
        (at, found.target)
    };
    let binds = if test_only(&at, text) { Binds::Deferred } else { Binds::Load };
    import_at(&at, target, binds)
}

/// A leaf of a `use` tree as a whole path: the paths of the groups around it
/// prefixed, `self` in a group being the group's own path.
pub(super) fn use_target(leaf: &Node, text: &str) -> Option<String> {
    let own = match leaf.kind() {
        "use_wildcard" => leaf.named_child(0).map_or("", |p| text_of(&p, text)),
        "self" if leaf.parent().is_some_and(|p| p.kind() == "use_list") => "",
        _ => text_of(leaf, text),
    };
    let mut parts = vec![own];
    let (mut child, mut at) = (*leaf, leaf.parent());
    while let Some(n) = at {
        match n.kind() {
            "use_declaration" => break,
            "scoped_use_list" => {
                if let Some(path) = n.child_by_field_name("path").filter(|p| p.id() != child.id()) {
                    parts.push(text_of(&path, text));
                }
            }
            _ => {}
        }
        (child, at) = (n, n.parent());
    }
    parts.reverse();
    let whole: Vec<&str> = parts.into_iter().filter(|p| !p.is_empty()).collect();
    Some(clean(&whole.join("::")))
}

/// Whether `node` is what the `use` patterns of `QUERY` capture.
pub(super) fn is_use_leaf(node: &Node) -> bool {
    const PATHS: &[&str] = &["identifier", "scoped_identifier", "crate", "self", "super", "metavariable"];
    let field = |p: &Node, name| p.child_by_field_name(name).is_some_and(|c| c.id() == node.id());
    node.kind() == "use_wildcard"
        || node.parent().is_some_and(|p| match p.kind() {
            "use_declaration" => PATHS.contains(&node.kind()) && field(&p, "argument"),
            "use_as_clause" => field(&p, "path"),
            "use_list" => PATHS.contains(&node.kind()),
            _ => false,
        })
}

/// A path written in code, and where its text ends.
#[derive(PartialEq, Eq)]
struct Found {
    target: String,
    end: usize,
}

/// The path that starts at `node` in code: the outermost of nested scoped
/// names, or a run of `a :: b` tokens inside a macro's arguments, which the
/// grammar leaves unparsed. None for anything that does not name a module.
fn inline_target(node: &Node, text: &str) -> Option<Found> {
    let in_attribute = inside(node, ATTRIBUTES);
    let found = match node.kind() {
        "scoped_identifier" | "scoped_type_identifier" => {
            let parent = node.parent();
            let inner = parent.is_some_and(|p| {
                p.kind().starts_with("scoped_") && p.child_by_field_name("path").is_some_and(|c| c.id() == node.id())
            });
            let attribute_path = parent.is_some_and(|p| p.kind() == "attribute");
            if inner || inside(node, &["use_declaration", "visibility_modifier"]) || in_attribute && !attribute_path {
                return None;
            }
            Found { target: clean(text_of(node, text)), end: node.end_byte() }
        }
        _ if node.parent().is_some_and(|p| p.kind() == "token_tree") && !in_attribute => token_run(node, text)?,
        _ => return None,
    };
    let first = found.target.split("::").next().unwrap_or_default();
    let names = matches!(first, "crate" | "self" | "super")
        || first.starts_with(|c: char| c.is_ascii_lowercase() || c == '_') && !PRIMITIVES.contains(&first);
    let tool = in_attribute && TOOLS.contains(&first);
    (names && !tool && found.target.contains("::")).then_some(found)
}

/// `a :: b :: c` among a token tree's children, from its first segment.
fn token_run(node: &Node, text: &str) -> Option<Found> {
    const SEGMENT: &[&str] = &["identifier", "crate", "self", "super"];
    // Mid-path (`x::a`) unless the `::` before it leads the path (`::a`).
    if let Some(before) = node.prev_sibling().filter(|p| p.kind() == "::")
        && before
            .prev_sibling()
            .is_some_and(|p| SEGMENT.contains(&p.kind()) || p.kind() == "primitive_type" || p.kind() == ">")
    {
        return None;
    }
    let mut segments = vec![text_of(node, text)];
    let mut last = *node;
    while let Some(next) = last.next_sibling().filter(|s| s.kind() == "::").and_then(|s| s.next_sibling())
        && SEGMENT.contains(&next.kind())
    {
        segments.push(text_of(&next, text));
        last = next;
    }
    (segments.len() > 1).then(|| Found { target: segments.join("::"), end: last.end_byte() })
}

/// Whether no path earlier in the file, written the same way, names the same
/// target: each earlier occurrence of the text is looked up in the tree, so
/// one in a comment, a string or a longer path does not count.
fn first_in_file(node: &Node, found: &Found, text: &str) -> bool {
    let start = node.start_byte();
    let (Some(needle), Some(before)) = (text.get(start..found.end), text.get(..start)) else { return true };
    let mut root = *node;
    while let Some(p) = root.parent() {
        root = p;
    }
    for (at, _) in before.match_indices(needle) {
        let mut here = root.descendant_for_byte_range(at, at.saturating_add(1));
        while let Some(n) = here.filter(|n| n.start_byte() == at) {
            let same_path = inline_target(&n, text).is_some_and(|f| f.target == found.target);
            let same_use = is_use_leaf(&n) && use_target(&n, text).is_some_and(|t| t == found.target);
            if same_path || same_use {
                return false;
            }
            here = n.parent();
        }
    }
    true
}

/// A path as one string: no whitespace, no generic arguments (`Vec::<u8>::new`
/// is `Vec::new`), no leading `::` (`::std::fs` is `std::fs`).
pub(super) fn clean(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    let mut depth = 0usize;
    for c in path.chars().filter(|c| !c.is_whitespace()) {
        match c {
            '<' => depth = depth.saturating_add(1),
            '>' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    let parts: Vec<&str> = out.split("::").filter(|s| !s.is_empty()).collect();
    parts.join("::")
}

/// Code compiled only for tests: under `#[cfg(test)]`, on the item or any
/// item around it, or `#![cfg(test)]` on the module. It never binds in the
/// crate that ships, so it binds later than load, if at all.
fn test_only(node: &Node, text: &str) -> bool {
    let mut at = Some(*node);
    while let Some(n) = at {
        let mut before = n.prev_sibling();
        while let Some(b) = before.filter(|b| matches!(b.kind(), "attribute_item" | "line_comment" | "block_comment")) {
            if b.kind() == "attribute_item" && cfg_test(&b, text) {
                return true;
            }
            before = b.prev_sibling();
        }
        if matches!(n.kind(), "source_file" | "declaration_list") {
            let mut cursor = n.walk();
            if n.named_children(&mut cursor).any(|c| c.kind() == "inner_attribute_item" && cfg_test(&c, text)) {
                return true;
            }
        }
        at = n.parent();
    }
    false
}

fn cfg_test(attribute: &Node, text: &str) -> bool {
    let bare: String = text_of(attribute, text).chars().filter(|c| !c.is_whitespace()).collect();
    bare.ends_with("[cfg(test)]")
}

/// `crate::a::b`, `self::a`, `super::a` as a repository path: the module's
/// path and then the item's (`crate::engine::glob::matches_any` from
/// `rust/src/x/y.rs` is `rust/src/engine/glob/matches_any`), so a rule on
/// `^rust/src/engine` holds either way. The crate root is a guess: the nearest
/// ancestor directory named `src`. Files are mapped as `rustc` maps them
/// (`a.rs` and `a/mod.rs` are `a`, `lib.rs` and `main.rs` the crate root); a
/// `mod` written inline in a file is not seen, so `super` inside one names
/// the module above the one it means. None for a crate, or a name a `use`
/// brought in.
fn relative(target: &str, from: &str) -> Option<String> {
    let mut segments = target.split("::").peekable();
    let mut base = match segments.next()? {
        "crate" => crate_root(from)?.to_owned(),
        "self" => module_of(from),
        "super" => dirname(&module_of(from)).to_owned(),
        _ => return None,
    };
    while segments.next_if_eq(&"super").is_some() {
        base = dirname(&base).to_owned();
    }
    let rest: Vec<&str> = segments.collect();
    Some(join(&base, &rest.join("/")))
}

fn crate_root(from: &str) -> Option<&str> {
    let mut at = dirname(from);
    loop {
        if at == "src" || at.ends_with("/src") {
            return Some(at);
        }
        if at.is_empty() {
            return None;
        }
        at = dirname(at);
    }
}

/// The module a file is, as a repository path.
fn module_of(from: &str) -> String {
    let bare = from.strip_suffix(".rs").unwrap_or(from);
    if let Some(dir) = bare.strip_suffix("/mod") {
        return dir.to_owned();
    }
    let dir = dirname(bare);
    let name = bare.rsplit('/').next().unwrap_or(bare);
    if matches!(name, "lib" | "main") && crate_root(from) == Some(dir) { dir.to_owned() } else { bare.to_owned() }
}

mod declares;
#[cfg(test)]
mod tests;
