//! The `modules` capability (see caps.rs): what each import of a file names,
//! read from the tree, and how a relative one resolves to a repository path.
//! Targets are read as written (ADR-0003 §2.2): nothing is resolved across
//! files beyond joining a relative path to the importing file's directory.
use std::collections::BTreeSet;

use tree_sitter::{Node, Tree};

use super::mounts::Manifest;
use super::packages::{PackageImport, Packages};
use super::{Captures, Pack, Span, captures, text_of};

/// How an import binds: what the cycle graph keeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Binds {
    /// When the module loads: an edge of the import graph.
    Load,
    /// Erased before it runs: `import type`.
    Erased,
    /// Later, or not at all: a dynamic `import()`, an import inside a
    /// function or under `if TYPE_CHECKING:`, the established ways to break
    /// a cycle.
    Deferred,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Import {
    /// As written, without its quotes: `../db`, `@prisma/client`, `..db`.
    pub target: String,
    /// 0-based: the first line of the import.
    pub line: usize,
    pub binds: Binds,
    /// The targets the names it imports are, where a name may be a module of
    /// its own: `from . import data` is `.data`. Empty where none can be.
    pub submodules: Vec<String>,
}

/// What `Modules::declares` reads: a file's tree, its text and its path.
pub type Declares = fn(&Tree, &str, &str) -> Vec<(String, usize)>;

pub struct Modules {
    /// One match per import; `read` turns a match into an `Import`.
    pub query: &'static str,
    pub read: fn(&Captures, &str) -> Option<Import>,
    /// A relative target as a repository path, extension and index file
    /// dropped (`../db` from `src/routes/a.ts` is `src/db`); None for a package.
    /// A `**` stands for a part the code builds when it runs (Bash's
    /// `$DIR/x.sh` is `**/x`): never followed, it may be any file it matches.
    pub relative: fn(&str, &str) -> Option<String>,
    /// An absolute target as a path under a source root (Python's `pkg.mod`
    /// is `pkg/mod`); None where an absolute target names a package.
    pub rooted: fn(&str) -> Option<String>,
    /// A file's node in the import graph (`src/a.ts` and `src/a/index.ts`
    /// are both `src/a`); None for a language whose imports are not followed
    /// as a graph.
    pub module_id: Option<fn(&str) -> String>,
    /// Whether a loop among the files' imports is a defect (`cycles`): not
    /// where files may load each other in a loop by design. The change map
    /// follows the imports either way.
    pub cycles: bool,
    /// Whether a relative target may go on past its module into an item of
    /// it (Rust's `crate::a::f` is in `a`): the change map lands it on the
    /// nearest module above that a file is.
    pub items: bool,
    /// The modules a file declares in files of their own, which are not
    /// imports (Rust's `mod x;`): each as the module id of the file it is,
    /// with its 0-based line. The change map's edges, from the declaring file.
    /// Where a file declares its nested modules, a module and one nested in
    /// it are one unit, and `cycles` counts no import between them.
    pub declares: Option<Declares>,
    /// Whether a match of `query` is an import that runs when the function
    /// around it is called, not when the module loads (`deferred-imports`,
    /// #14). Not one only a type checker reads, nor one only a script's entry
    /// runs. None where the language has no such import worth counting.
    pub local: Option<fn(&Captures, &str) -> bool>,
    /// The contents of string literals: blanked with comments, so a pattern
    /// in a string is not a call. `@text` is a node of text; `@body` a node
    /// whose text lies between children that are code.
    pub strings: &'static str,
    /// Which third-party package an import names (`dependencies`, #33);
    /// None for a language without packages (Bash sources files).
    pub packages: Option<&'static Packages>,
    /// The manifest that says where the repository's own bare imports land
    /// (`tidemark impact`, ADR-0006 §2.2); None where the pack reads none.
    pub manifest: Option<&'static Manifest>,
}

/// Every import in `tree`, in source order.
pub fn imports_of(pack: &Pack, path: &str, tree: &Tree, text: &str) -> Vec<Import> {
    let Some(cap) = pack.caps.modules else { return Vec::new() };
    let mut out: Vec<Import> =
        captures(pack, path, tree, text, cap.query).iter().filter_map(|m| (cap.read)(m, text)).collect();
    out.sort_by_key(|i| i.line);
    out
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

/// The imports in `tree` that `Modules::local` keeps, in source order.
pub fn local_imports_of(pack: &Pack, path: &str, tree: &Tree, text: &str) -> Vec<Import> {
    let Some((cap, local)) = pack.caps.modules.and_then(|c| Some((c, c.local?))) else { return Vec::new() };
    let mut out: Vec<Import> = captures(pack, path, tree, text, cap.query)
        .iter()
        .filter(|m| local(m, text))
        .filter_map(|m| (cap.read)(m, text))
        .collect();
    out.sort_by_key(|i| i.line);
    out
}

/// The spans of string contents in `tree`, in source order.
pub fn strings_of(pack: &Pack, path: &str, tree: &Tree, text: &str) -> Vec<Span> {
    let Some(cap) = pack.caps.modules else { return Vec::new() };
    let mut out = Vec::new();
    for m in captures(pack, path, tree, text, cap.strings) {
        out.extend(m.all("text").map(|n| Span::of(&n)));
        for body in m.all("body") {
            gaps(&body, &mut out);
        }
    }
    out.sort_by_key(|s| (s.start_byte, s.end_byte));
    out
}

/// The parts of `node` between its named children: text the grammar leaves
/// without a node of its own, around children that are code (a heredoc's
/// expansions). A child that is text is captured as `@text` besides.
fn gaps(node: &Node, out: &mut Vec<Span>) {
    let mut from = (node.start_byte(), node.start_position().row);
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        gap(from, (child.start_byte(), child.start_position().row), out);
        from = (child.end_byte(), child.end_position().row);
    }
    gap(from, (node.end_byte(), node.end_position().row), out);
}

fn gap(from: (usize, usize), to: (usize, usize), out: &mut Vec<Span>) {
    if to.0 > from.0 {
        out.push(Span { start_byte: from.0, end_byte: to.0, start_line: from.1, end_line: to.1 });
    }
}

/// Whether `node` sits inside a node of one of `kinds`.
pub(in crate::lang) fn inside(node: &Node, kinds: &[&str]) -> bool {
    let mut at = node.parent();
    while let Some(n) = at {
        if kinds.contains(&n.kind()) {
            return true;
        }
        at = n.parent();
    }
    false
}

/// The text of `node` without its quotes: a string literal's value as written.
pub(in crate::lang) fn unquoted(node: &Node, text: &str) -> String {
    let bare: String = text_of(node, text).chars().filter(|c| !matches!(c, '"' | '\'' | '`')).collect();
    bare.trim().to_owned()
}

/// An import of `target` at the first line of `at`; None for an empty target.
pub(in crate::lang) fn import_at(at: &Node, target: String, binds: Binds) -> Option<Import> {
    (!target.is_empty()).then(|| Import { target, line: at.start_position().row, binds, submodules: Vec::new() })
}

/// The directory of a repository path: "" at the root.
pub fn dirname(path: &str) -> &str {
    path.rfind('/').and_then(|i| path.get(..i)).unwrap_or_default()
}

/// `rel` joined to `dir` with `.` and `..` folded; a `..` above the root is kept.
pub fn join(dir: &str, rel: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in dir.split('/').chain(rel.split('/')) {
        match part {
            "" | "." => {}
            ".." if parts.last().is_some_and(|p| *p != "..") => {
                parts.pop();
            }
            _ => parts.push(part),
        }
    }
    if parts.is_empty() { ".".to_owned() } else { parts.join("/") }
}

/// `path` without the first of `suffixes` it ends with.
pub(in crate::lang) fn strip_any<'p>(path: &'p str, suffixes: &[&str]) -> &'p str {
    suffixes.iter().find_map(|s| path.strip_suffix(s)).unwrap_or(path)
}

/// A `./` or `../` target joined to the importing file's directory.
pub(in crate::lang) fn dotted_path(target: &str, from: &str) -> Option<String> {
    (target.starts_with("./") || target.starts_with("../")).then(|| join(dirname(from), target))
}

#[cfg(test)]
mod tests;
