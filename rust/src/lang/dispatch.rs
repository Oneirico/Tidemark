//! The `dispatch` capability (see caps.rs): where code branches on a tag
//! (`x.kind === "a"`, a switch's cases, `x in ("a", "b")`), the literal
//! tables keyed by tags, and the lookups that index a table by a subject.
//! The queries find the shapes; the pack's functions say which nodes are a
//! subject and which a tag, so a call or `typeof x` is never mistaken for one.
use tree_sitter::Node;

/// What a pack provides for this capability.
pub struct Dispatch {
    /// Each match captures one `@subject` compared with one `@tag`: an
    /// equality either way round, one case of a switch, one member of a list
    /// a subject is tested against.
    pub branches: &'static str,
    /// Each match captures one `@table`: a literal mapping keys to values.
    pub tables: Option<&'static str>,
    /// Each match captures one `@subject` a table is indexed by:
    /// `PACKS[file.lang]`, `HANDLERS.get(kind)`.
    pub lookups: &'static str,
    /// The name `node` reads, dotted as written (`file.lang`), or `None`
    /// when it is not a plain name or reads the environment.
    pub subject: fn(Node, &str) -> Option<String>,
    /// The tag `node` is: a short identifier-like string, a symbol, a
    /// `Kind.Member` constant.
    pub tag: fn(Node, &str) -> Option<String>,
    /// A table's entries: each key that is a tag, with its value's shape.
    pub entries: fn(Node, &str) -> Vec<Entry>,
    /// Whether adding a tag fails at the place `node` (a `@tag` or a
    /// `@table`) stands in, rather than passing it by: read from what the
    /// source says of itself, since a pack has no types. `None` when the
    /// language has no such form, or `tag` leaves those places out already.
    pub exhaustive: Option<fn(Node, &str) -> bool>,
}

/// A table's key, with the shape of its value when it has one of note.
pub struct Entry {
    pub key: String,
    pub shape: Option<Shape>,
    /// The value as written, when it is an expression (not a method's body):
    /// two members given the same one are a record's fields (#111).
    pub value: Option<String>,
}

impl Entry {
    /// The entry `key: value`, read from the value's node.
    pub fn of(key: String, value: Option<Node>, text: &str, shape: fn(Node, &str) -> Option<Shape>) -> Entry {
        Entry {
            key,
            shape: value.and_then(|v| shape(v, text)),
            value: value.and_then(|v| text.get(v.byte_range())).map(str::to_owned),
        }
    }
}

/// What a table's value is. A per-member table maps every member to one
/// shape (a label, a handler); a record's fields are of every kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Shape {
    String,
    Number,
    Regex,
    Array,
    Object,
    Function,
    /// `true`, `false`, `null` and their kin.
    Bool,
}

/// A tag's text: an identifier-like word of at most 40 characters, which may
/// hold `.`, `:`, `/` and `-` (`text/plain`, `s3:get`), not a sentence.
pub fn is_tag(s: &str) -> bool {
    let mut chars = s.chars();
    let first = chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_');
    first && s.len() <= 40 && chars.all(|c| c.is_ascii_alphanumeric() || "_.:/-".contains(c))
}

/// `Kind.Member`: a capitalised namespace and one member, as enums are read.
pub fn is_constant(s: &str) -> bool {
    let word = |w: &str| {
        let mut chars = w.chars();
        chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    match s.split_once('.') {
        Some((space, member)) => space.starts_with(|c: char| c.is_ascii_uppercase()) && word(space) && word(member),
        None => false,
    }
}

/// The name a chain of field reads spells: `a.b.c`, from `base` names and
/// `field` nodes whose object is the field `object` and member the field
/// `member` (or the last named child when the grammar names no field).
pub fn dotted(
    node: Node,
    text: &str,
    base: &[&str],
    field: &str,
    object: &str,
    member: Option<&str>,
) -> Option<String> {
    let kind = node.kind();
    if base.contains(&kind) {
        return text.get(node.byte_range()).map(str::to_owned);
    }
    if kind != field {
        return None;
    }
    let left = dotted(node.child_by_field_name(object)?, text, base, field, object, member)?;
    let right = match member {
        Some(m) => node.child_by_field_name(m)?,
        None => super::functions::last_named(&node)?,
    };
    // The member must be a plain name: `a[b]` or `a.#b` is not a field read.
    (right.kind() == "identifier" || right.kind() == "property_identifier")
        .then(|| format!("{left}.{}", text.get(right.byte_range()).unwrap_or_default()))
}

/// The text of a string node with no interpolation and no escapes: its one
/// named child of kind `content`, if that is all it holds.
pub fn plain_string(node: Node, text: &str, content: &str) -> Option<String> {
    let mut cursor = node.walk();
    let mut parts = node.named_children(&mut cursor).filter(|c| !matches!(c.kind(), "string_start" | "string_end"));
    let only = parts.next().filter(|c| c.kind() == content)?;
    if parts.next().is_some() {
        return None;
    }
    text.get(only.byte_range()).filter(|s| is_tag(s)).map(str::to_owned)
}
