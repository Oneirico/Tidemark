//! The `styles` capability (see caps.rs): the literal values written in style
//! objects (`style-literals`). The pack says what a style object is and which
//! of its values are literals; the check says which literal is a hand-typed
//! size, colour or stacking order.
use tree_sitter::Tree;

use crate::lang::stylesheet::embedded::Embedded;

/// A literal written as a style property's value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StyleValue {
    /// camelCase, as React writes it: `padding-top` reads `paddingTop`.
    pub property: String,
    pub value: Literal,
    /// 0-based.
    pub row: usize,
    /// A JSX attribute's own string (`<path stroke="#333">`), not a style
    /// object's value: an SVG's `width="24"` is its geometry, so only a
    /// colour in one is judged.
    pub attribute: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Literal {
    /// A number as written: `8`, `-1`, `1.5`.
    Number(String),
    /// A string's contents, without interpolation: `"8px 12px"`.
    String(String),
}

impl Literal {
    pub fn as_str(&self) -> &str {
        match self {
            Literal::Number(s) | Literal::String(s) => s,
        }
    }
}

pub struct Styles {
    /// Every literal value of every style object in the file, once each, in order.
    pub values: fn(&Tree, &str) -> Vec<StyleValue>,
    /// The CSS written in the file's strings (#151), in order.
    pub sheets: fn(&Tree, &str) -> Vec<Embedded>,
    /// Whether a text can hold any: false for most, without parsing it.
    pub may_hold_sheets: fn(&str) -> bool,
}

/// `padding-top` → `paddingTop`; a custom property (`--gap`) is left as written.
pub fn camel(name: &str) -> String {
    if name.starts_with("--") {
        return name.to_owned();
    }
    let mut out = String::with_capacity(name.len());
    let mut upper = false;
    for c in name.chars() {
        if c == '-' {
            upper = !out.is_empty();
        } else if upper {
            out.extend(c.to_uppercase());
            upper = false;
        } else {
            out.push(c);
        }
    }
    out
}
