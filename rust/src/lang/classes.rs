//! The `classes` capability (#71): every class-like type a file declares —
//! its name, its kind, and how many methods it has. The pack reads the
//! declarations; the methods are the functions whose `owner` (#69) is the
//! class, so a Rust or Go type counts the methods of every `impl` or receiver
//! in the file. A kind is read from the declaration, never by resolving an
//! import: a class whose base is another module's exception is a `class`. In
//! Rust and Go, which mark no record, a struct's methods decide (#81).
use tree_sitter::Tree;

use super::functions::functions_of;
use super::{Pack, Span};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Data with named fields: a dataclass, a struct, an interface of fields.
    Record,
    Exception,
    /// Methods to implement: a protocol, a trait, an interface with methods.
    Interface,
    Enum,
    /// Any other class.
    Class,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Record => "record",
            Kind::Exception => "exception",
            Kind::Interface => "interface",
            Kind::Enum => "enum",
            Kind::Class => "class",
        }
    }
}

/// A declaration as the pack reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Declared {
    pub name: String,
    pub kind: Kind,
    /// The whole declaration.
    pub span: Span,
    /// Methods declared without a body (a trait's required `fn`, an
    /// interface's method signature): no function, but a method all the same.
    pub signatures: usize,
}

pub struct Classes {
    /// Every class-like type the file declares, in source order, nested ones
    /// included.
    pub classes: fn(&Tree, &str) -> Vec<Declared>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Class {
    pub name: String,
    pub kind: Kind,
    pub span: Span,
    pub methods: usize,
    /// The methods written outside the declaration (an `impl`, a Go
    /// receiver), so that a type's size is its declaration and its methods,
    /// as a Python class's body is (#81).
    pub outside: Vec<Span>,
}

/// Every class in `tree`, in source order, with its methods counted.
pub fn classes_of(pack: &Pack, tree: &Tree, text: &str) -> Vec<Class> {
    let Some(cap) = pack.caps.classes else { return Vec::new() };
    let declared = (cap.classes)(tree, text);
    let mut classes: Vec<Class> = declared
        .iter()
        .map(|d| Class { name: d.name.clone(), kind: d.kind, span: d.span, methods: d.signatures, outside: Vec::new() })
        .collect();
    for f in functions_of(pack, tree, text) {
        let Some(owner) = f.owner.as_deref() else { continue };
        let Some(class) = holder(&declared, owner, &f.span).and_then(|i| classes.get_mut(i)) else { continue };
        class.methods = class.methods.saturating_add(1);
        if !within(&f.span, &class.span) {
            class.outside.push(f.span);
        }
    }
    classes
}

/// Which class named `owner` a method at `span` belongs to: the innermost one
/// holding it — two nested `Config`s are two classes — or, for a method
/// written outside its type (`impl`, a Go receiver), the first so named.
fn holder(declared: &[Declared], owner: &str, span: &Span) -> Option<usize> {
    let named = || declared.iter().enumerate().filter(|(_, d)| d.name == owner);
    named()
        .filter(|(_, d)| within(span, &d.span))
        .min_by_key(|(_, d)| d.span.end_byte.saturating_sub(d.span.start_byte))
        .or_else(|| named().next())
        .map(|(i, _)| i)
}

fn within(inner: &Span, outer: &Span) -> bool {
    outer.start_byte <= inner.start_byte && inner.end_byte <= outer.end_byte
}

#[cfg(test)]
mod tests;
