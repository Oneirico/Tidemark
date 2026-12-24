//! What a description's expression says, when this file says all of it: a
//! string literal through the conversions Rust asks for (`Some("…".into())`,
//! `Cow::Borrowed("…")`), a `concat!` of literals, a constant of either.
//! Anything else (a `format!`, a constant from another file, an
//! `include_str!`) is not read: a guess would accuse text nobody wrote.
use tree_sitter::{Node, Parser, Tree};

use super::names::Names;
use crate::lang::literals::items;
use crate::lang::rust::text::{in_test, literal};
use crate::lang::text::each_node;
use crate::lang::text_of;

/// Methods that hand on the string they are called on.
const KEEPS: &[&str] = &["into", "to_string", "to_owned"];

/// Functions that hand on the string they are given.
const WRAPS: &[&str] = &["Some", "String::from", "Cow::Borrowed", "Cow::Owned", "Cow::from"];

/// Macros of literals alone. `indoc!` also takes the indentation off, which
/// no pattern reads.
const JOINS: &[&str] = &["concat", "indoc", "indoc::indoc"];

/// How deep an expression, or a constant of a constant, is followed.
const DEPTH: usize = 16;

/// Text that was parsed, and the 0-based row it starts at in the file.
#[derive(Clone, Copy)]
pub struct Source<'s> {
    pub text: &'s str,
    pub row: usize,
}

/// What an expression says, and the 0-based row its text is written on.
pub struct Said {
    pub text: String,
    pub row: usize,
}

struct Const<'t> {
    name: &'t str,
    value: Node<'t>,
    /// Declared in an `impl` or a trait, so reached as `Self::NAME`.
    member: bool,
}

/// The constants a file declares outside its tests, with the file's text.
pub struct Consts<'t> {
    all: Vec<Const<'t>>,
    text: &'t str,
}

impl<'t> Consts<'t> {
    pub fn of(tree: &'t Tree, text: &'t str, names: &Names) -> Self {
        let mut all = Vec::new();
        each_node(tree, |n| {
            if !matches!(n.kind(), "const_item" | "static_item") || in_test(&n, text) {
                return;
            }
            let (Some(name), Some(value)) = (n.child_by_field_name("name"), n.child_by_field_name("value")) else {
                return;
            };
            let holder = n.parent().and_then(|list| list.parent());
            let member = holder.is_some_and(|h| matches!(h.kind(), "impl_item" | "trait_item"));
            let name = text_of(&name, text);
            if member || !names.binds(name) {
                all.push(Const { name, value, member });
            }
        });
        Self { all, text }
    }

    pub fn said(&self, node: Node, source: Source) -> Option<Said> {
        self.read(node, source, DEPTH)
    }

    fn read(&self, node: Node, source: Source, depth: usize) -> Option<Said> {
        let left = depth.checked_sub(1)?;
        let text = source.text;
        let row = source.row.saturating_add(node.start_position().row);
        match node.kind() {
            "string_literal" | "raw_string_literal" => Some(Said { text: contents(&node, text)?, row }),
            "parenthesized_expression" | "reference_expression" | "return_expression" => {
                self.read(items(&node).pop()?, source, left)
            }
            "call_expression" => {
                if let Some((value, method)) = called(node, text) {
                    return KEEPS.contains(&method).then(|| self.read(value, source, left))?;
                }
                let function = text_of(&node.child_by_field_name("function")?, text);
                let wraps = WRAPS.iter().any(|w| function == *w || function.ends_with(&format!("::{w}")));
                let args = items(&node.child_by_field_name("arguments")?);
                wraps.then(|| self.read(*args.first()?, source, left))?
            }
            "macro_invocation" => Some(Said { text: joined(node, text)?, row }),
            "identifier" => self.constant(text_of(&node, text), false, left),
            "scoped_identifier" => match text_of(&node, text).split_once("::")? {
                ("Self", name) => self.constant(name, true, left),
                ("self", name) => self.constant(name, false, left),
                _ => None,
            },
            _ => None,
        }
    }

    /// The constant `name`, unless the file declares two: which one is meant
    /// depends on where each is in scope.
    fn constant(&self, name: &str, member: bool, depth: usize) -> Option<Said> {
        let mut found = self.all.iter().filter(|c| c.name == name && c.member == member);
        let one = found.next()?;
        if found.next().is_some() {
            return None;
        }
        self.read(one.value, Source { text: self.text, row: 0 }, depth)
    }
}

/// The receiver and the method of `value.method(…)`.
pub fn called<'t, 's>(call: Node<'t>, text: &'s str) -> Option<(Node<'t>, &'s str)> {
    let function = call.child_by_field_name("function").filter(|f| f.kind() == "field_expression")?;
    Some((function.child_by_field_name("value")?, text_of(&function.child_by_field_name("field")?, text)))
}

/// The value of `key: …` in a struct literal.
pub fn field<'t>(literal: Node<'t>, key: &str, text: &str) -> Option<Node<'t>> {
    items(&literal.child_by_field_name("body")?)
        .into_iter()
        .filter(|f| f.kind() == "field_initializer")
        .find(|f| f.child_by_field_name("field").is_some_and(|n| text_of(&n, text) == key))?
        .child_by_field_name("value")
}

/// What the local `name` was last declared as, before it in its function.
pub fn local<'t>(name: Node<'t>, text: &str) -> Option<Node<'t>> {
    let wanted = text_of(&name, text);
    let mut at = name;
    while at.kind() != "function_item" {
        let mut before = at.prev_named_sibling();
        while let Some(n) = before {
            let pattern = n.child_by_field_name("pattern").filter(|_| n.kind() == "let_declaration");
            if pattern.is_some_and(|p| text_of(&p, text) == wanted) {
                return n.child_by_field_name("value");
            }
            before = n.prev_named_sibling();
        }
        at = at.parent()?;
    }
    None
}

/// `text`, parsed as Rust: what a macro's or an attribute's tokens would be as code.
pub fn parse(text: &str) -> Option<Tree> {
    let mut parser = Parser::new();
    parser.set_language(&crate::lang::rust::grammar(".rs")?).ok()?;
    parser.parse(text, None)
}

/// The literals of `concat!("a", "b")`, joined; none if one argument is not one.
fn joined(node: Node, text: &str) -> Option<String> {
    let name = text_of(&node.child_by_field_name("macro")?, text);
    let tokens = items(&node).into_iter().find(|c| c.kind() == "token_tree").filter(|_| JOINS.contains(&name))?;
    items(&tokens).iter().map(|t| contents(t, text)).collect()
}

/// A string literal's contents as the compiler reads them: a description is
/// often broken with `\` at a line's end, which leaves no line break in it.
fn contents(node: &Node, text: &str) -> Option<String> {
    let (from, to) = literal(node, text)?;
    let written = text.get(from..to)?;
    // A byte or a C string is not text a description can be.
    match text_of(node, text).chars().next()? {
        '"' => Some(unescaped(written)),
        'r' => Some(written.to_owned()),
        _ => None,
    }
}

fn unescaped(written: &str) -> String {
    let mut out = String::with_capacity(written.len());
    let mut rest = written;
    while let Some((before, after)) = rest.split_once('\\') {
        out.push_str(before);
        let mut chars = after.chars();
        let escape = chars.next();
        rest = chars.as_str();
        match escape {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('0') => out.push('\0'),
            Some('\n' | '\r') => rest = rest.trim_start(),
            Some('x') => {
                let (code, then) = rest.split_at_checked(2).unwrap_or((rest, ""));
                out.extend(character(code));
                rest = then;
            }
            Some('u') => {
                let (code, then) = rest.split_once('}').unwrap_or((rest, ""));
                out.extend(character(code.trim_start_matches('{')));
                rest = then;
            }
            other => out.extend(other),
        }
    }
    out.push_str(rest);
    out
}

fn character(hex: &str) -> Option<char> {
    u32::from_str_radix(&hex.replace('_', ""), 16).ok().and_then(char::from_u32)
}
