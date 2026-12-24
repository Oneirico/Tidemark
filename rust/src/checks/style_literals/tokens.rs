//! What the tree's own tokens say of a value (#146): which one it equals, and
//! which one a style reads that nothing defines.
use std::collections::BTreeSet;

use super::ID;
use super::rules::{Found, Rules, UNDEFINED, is_colour, wildcard};
use crate::checks::custom_properties::{Index, Properties, Token};
use crate::checks::finding::{Finding, Severity};
use crate::lang::styles::Literal;
use crate::lang::stylesheet::names::missing;
use crate::lang::stylesheet::parts;

/// How many tokens of one value a message names: the most read first.
const NAMED: usize = 2;

/// A value typed by hand, in its parts, and where it is.
pub struct Typed<'a> {
    pub rel: &'a str,
    /// In a whole page, which has the tokens it defines and not its package's.
    pub page: bool,
    pub property: &'a str,
    pub parts: &'a [&'a str],
}

/// What to say of `found` instead, when a part of the value typed by hand is
/// a token's: `this is `--ink``. None leaves the message as it is.
pub fn named(index: &Index, rules: &Rules, value: &Typed, found: &Found) -> Option<String> {
    let Typed { rel, page, property, parts } = *value;
    // `0` beside a length typed by hand is no choice, so it is no token's.
    let choice = |p: &str| is_colour(p) == (found.kind == "colour") && !rules.allowed(p) && !rules.allowed_zero(p);
    let mut seen = BTreeSet::new();
    let mut said = Vec::new();
    for part in parts.iter().filter(|p| choice(p) && seen.insert(**p)) {
        let tokens = index.tokens_for(rel, page, property, part);
        if !tokens.is_empty() {
            let subject = if parts.len() == 1 { "this".to_owned() } else { format!("`{part}`") };
            said.push(format!("{subject} is {}", either(&tokens)));
        }
    }
    (!said.is_empty()).then(|| format!("{}; take it from the token", said.join(", ")))
}

fn either(tokens: &[Token]) -> String {
    let name = |t: &Token| {
        let changes = if t.changes { " (which another rule changes)" } else { "" };
        format!("`{}`{changes}", t.name)
    };
    tokens.iter().take(NAMED).map(name).collect::<Vec<_>>().join(" or ")
}

/// The parts of a style object's value, apart as `Rules::judge` takes them;
/// a number alone is a length in `px` where React makes it one.
pub fn object_parts(property: &str, value: &Literal) -> Vec<String> {
    match value {
        Literal::Number(n) if matches!(property, "zIndex" | "lineHeight") => vec![n.clone()],
        Literal::Number(n) => vec![format!("{n}px")],
        Literal::String(s) => parts(s).into_iter().map(str::to_owned).collect(),
    }
}

/// The tokens one file reads that nothing defines, one finding a name.
pub struct Undefined<'a> {
    properties: &'a Properties<'a>,
    /// `supplied`: the names something outside the tree gives. With none
    /// said, what may be supplied is worked out, and passes.
    supplied: Option<&'a [String]>,
    seen: BTreeSet<String>,
}

impl<'a> Undefined<'a> {
    pub fn new(properties: &'a Properties<'a>, supplied: Option<&'a [String]>) -> Undefined<'a> {
        Undefined { properties, supplied, seen: BTreeSet::new() }
    }

    pub fn read(&mut self, rel: &str, row: usize, value: &str) -> Vec<Finding> {
        let index = self.properties.index();
        let mut out = Vec::new();
        for token in missing(value, |t| index.defines(t)) {
            let supplied = match self.supplied {
                Some(names) => names.iter().any(|n| wildcard(n, token)),
                None => index.may_be_supplied(token),
            };
            if supplied || !self.seen.insert(token.to_owned()) {
                continue;
            }
            let message = format!(
                "`var({token})`: nothing in the repository defines `{token}` and there is no fallback, so the declaration has no effect; define it, or read the token that was meant"
            );
            let line = super::line(row);
            out.push(Finding::new(ID, UNDEFINED, Severity::Medium, rel, line, token, &message));
        }
        out
    }
}
