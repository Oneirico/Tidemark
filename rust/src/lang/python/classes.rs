//! The `classes` capability for Python (see ../classes.rs). The kind is read
//! from the decorators and the bases as written: `@dataclass` (or attrs), a
//! `NamedTuple`, `TypedDict` or pydantic `BaseModel` base is a record, whatever
//! methods it has; `Enum` and its kin an enum; `Protocol` or `ABC` an
//! interface; a built-in exception, or a class this file already read as one,
//! an exception.
use tree_sitter::{Node, Tree};

use crate::lang::classes::{Classes, Declared, Kind};
use crate::lang::seams::bare;
use crate::lang::text::each_node;
use crate::lang::{Span, text_of};

pub(in crate::lang) static CAP: Option<&Classes> = Some(&Classes { classes });

const RECORD_DECORATORS: &[&str] = &["dataclass", "s", "attrs", "define", "frozen", "mutable"];
const RECORD_BASES: &[&str] = &["NamedTuple", "TypedDict", "BaseModel"];
const ENUM_BASES: &[&str] = &["Enum", "IntEnum", "StrEnum", "Flag", "IntFlag"];
const INTERFACE_BASES: &[&str] = &["Protocol", "ABC", "ABCMeta"];
/// The built-in exceptions a class is most often derived from: names Python
/// defines, so reading them resolves no import.
const EXCEPTION_BASES: &[&str] = &[
    "BaseException",
    "Exception",
    "ArithmeticError",
    "AssertionError",
    "AttributeError",
    "ConnectionError",
    "EnvironmentError",
    "IOError",
    "ImportError",
    "IndexError",
    "KeyError",
    "LookupError",
    "NotImplementedError",
    "OSError",
    "PermissionError",
    "RuntimeError",
    "StopIteration",
    "TimeoutError",
    "TypeError",
    "UnicodeError",
    "ValueError",
    "Warning",
    "UserWarning",
    "DeprecationWarning",
];

fn classes(tree: &Tree, text: &str) -> Vec<Declared> {
    let mut out: Vec<Declared> = Vec::new();
    each_node(tree, |n| {
        if n.kind() != "class_definition" {
            return;
        }
        let Some(name) = n.child_by_field_name("name") else { return };
        let bases = bases(&n, text);
        let derived = |kind: Kind| bases.iter().any(|b| out.iter().any(|d| d.kind == kind && &d.name == b));
        let kind = if decorated(&n, text) || bases.iter().any(|b| RECORD_BASES.contains(&b.as_str())) {
            Kind::Record
        } else if bases.iter().any(|b| ENUM_BASES.contains(&b.as_str())) || derived(Kind::Enum) {
            Kind::Enum
        } else if bases.iter().any(|b| INTERFACE_BASES.contains(&b.as_str())) {
            Kind::Interface
        } else if bases.iter().any(|b| EXCEPTION_BASES.contains(&b.as_str())) || derived(Kind::Exception) {
            Kind::Exception
        } else {
            Kind::Class
        };
        out.push(Declared { name: text_of(&name, text).to_owned(), kind, span: Span::of(&n), signatures: 0 });
    });
    out
}

/// The bases as written, bare (`typing.Protocol[T]` is `Protocol`), and a
/// `metaclass=ABCMeta` as one more.
fn bases(node: &Node, text: &str) -> Vec<String> {
    let Some(list) = node.child_by_field_name("superclasses") else { return Vec::new() };
    let mut cursor = list.walk();
    let written: Vec<Node> = list.named_children(&mut cursor).collect();
    written
        .iter()
        .filter_map(|b| match b.kind() {
            "keyword_argument" => b.child_by_field_name("value"),
            _ => Some(*b),
        })
        .map(|b| bare(text_of(&b, text)))
        .collect()
}

/// `@dataclass`, `@dataclasses.dataclass(frozen=True)`, `@attr.s`, `@define`.
fn decorated(node: &Node, text: &str) -> bool {
    let Some(holder) = node.parent().filter(|p| p.kind() == "decorated_definition") else { return false };
    let mut cursor = holder.walk();
    let decorators: Vec<Node> = holder.named_children(&mut cursor).filter(|d| d.kind() == "decorator").collect();
    decorators.iter().any(|d| {
        let written = text_of(d, text).trim_start_matches('@');
        RECORD_DECORATORS.contains(&bare(written).as_str())
    })
}
