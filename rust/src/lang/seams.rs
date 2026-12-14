//! The `seams` capability (see caps.rs): what a language declares for other
//! types to implement — an interface, an abstract class, a trait — what
//! implements one, what a call calls, and which functions are free functions
//! run as written (`single-implementation`). A pack answers per node, so one
//! pack's grammars may disagree on a kind (TypeScript's `interface`, absent
//! from JavaScript); the check walks the trees and counts across files.
use tree_sitter::Node;

pub struct Seams {
    /// The name node of the abstraction `node` declares, if it declares one.
    pub abstraction: for<'t> fn(Node<'t>, &str) -> Option<Node<'t>>,
    /// What `node` implements, if it is an implementation.
    pub implements: fn(Node, &str) -> Vec<Implements>,
    /// The name node of what `node` calls, if it is a call: `g` in `a.b.g(x)`.
    pub callee: for<'t> fn(Node<'t>, &str) -> Option<Node<'t>>,
    /// If `node`, a function, is a free function at the top of its module
    /// that runs as written — not a method or a nested function, with no
    /// decorator, attribute or module directive around it, and no claim to
    /// the type checker (a type guard) — its whole definition, name included
    /// (`const load = () => …` for the arrow function).
    pub plain: for<'t> fn(Node<'t>, &str) -> Option<Node<'t>>,
    /// Whether `node` is an import: the names in it are no use of them.
    pub import: fn(Node) -> bool,
    /// For a language whose types implement an abstraction without naming it
    /// (Go's interfaces): what `node` gives a type, by the type's bare name —
    /// a method, or another type whose members it takes on. The check counts
    /// a type whose members, across every file, include all of an
    /// abstraction's own as implementing it.
    pub members: Option<Members>,
}

/// Each type `node` gives a member, by the type's bare name.
pub type Members = fn(Node, &str) -> Vec<(String, Member)>;

/// What a type has, for `Seams::members`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Member {
    /// A method, by name: `Get`.
    Method(String),
    /// A type embedded or aliased, bare: its members are this type's too.
    Embeds(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Implements {
    /// The abstraction, bare: `Store` for `db.Store<T>`.
    pub seam: String,
    /// What implements it, bare: a class, a type, the name an object is bound to.
    pub by: String,
    /// It implements the abstraction for types the code does not name: a
    /// blanket `impl<T> Tr for T`, or an interface built on it, so it counts
    /// as many.
    pub open: bool,
    /// It is an object typed as the abstraction (`const memory: Store = { … }`,
    /// a factory returning one), not a type of its own. It counts towards a
    /// second, but alone the abstraction is that object's type — the name a
    /// class would have given it — not one ahead of need.
    pub object: bool,
}

/// A name as written, bare: generics and arguments dropped, then the last
/// segment of a path (`crate::db::Store<T>`, `db.Store[int]` → `Store`).
pub fn bare(written: &str) -> String {
    let head = written.split(['<', '[', '(', '{']).next().unwrap_or(written);
    let last = head.rsplit(['.', ':']).next().unwrap_or(head);
    last.trim().to_owned()
}

/// An implementation of `seam` by `by`, both as written.
pub(in crate::lang) fn implements(seam: &str, by: &str) -> Implements {
    Implements { seam: bare(seam), by: bare(by), open: false, object: false }
}

/// Whether `node`'s parent is of one of `kinds`.
pub(in crate::lang) fn parent_is(node: &Node, kinds: &[&str]) -> bool {
    node.parent().is_some_and(|p| kinds.contains(&p.kind()))
}

#[cfg(test)]
mod tests;
