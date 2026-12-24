//! Which literal is a hand-typed size, colour or stacking order. Pure string
//! work over what the pack found; the settings are read once per run.
use std::sync::LazyLock;

use regex::Regex;

use crate::lang::styles::{Literal, StyleValue};

/// Spacing and size: what one shared scale should give.
pub const SIZES: &[&str] = &[
    "padding*",
    "margin*",
    "gap",
    "rowGap",
    "columnGap",
    "fontSize",
    "lineHeight",
    "width",
    "height",
    "minWidth",
    "maxWidth",
    "minHeight",
    "maxHeight",
    "top",
    "left",
    "right",
    "bottom",
    "inset*",
    "borderRadius",
    "border*Radius",
];

/// Values that are no choice on a scale.
pub const ALLOW: &[&str] = &["0", "auto"];

/// A token read that nothing defines (#146): no value typed by hand, so it is
/// `tokens`' to find.
pub const UNDEFINED: &str = "undefined-token";

pub const KINDS: &[&str] = &["size", "colour", "z-index", UNDEFINED];

/// A length typed by hand: a bare number, or one in px, rem, em or pt.
/// `vh`, `vw`, `fr`, `ch` are proportions of something else, not a scale's step.
static LENGTH: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^[-+]?(?:\d+\.?\d*|\.\d+)(?:px|rem|em|pt)?$").ok());
static PERCENT: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"^[-+]?(?:\d+\.?\d*|\.\d+)%$").ok());
/// `#fff`, `#ffffff`, `#ffffff80`, `rgb(…)`, `rgba(…)`, `hsl(…)`, `hsla(…)`.
static COLOUR: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:^|[^\w&])#(?:[0-9a-f]{3,4}|[0-9a-f]{6}|[0-9a-f]{8})\b|\b(?:rgba?|hsla?)\(").ok()
});

pub struct Rules {
    pub sizes: Vec<String>,
    pub allow: Vec<String>,
    pub percentages: bool,
    pub ignore: Vec<String>,
}

/// One hand-typed value: its kind, the declaration as shown and what to say of it.
pub struct Found {
    pub kind: &'static str,
    pub shown: String,
    pub said: String,
}

impl Rules {
    pub fn judge(&self, v: &StyleValue) -> Vec<Found> {
        let written = match &v.value {
            Literal::Number(n) => n.clone(),
            Literal::String(s) => format!("\"{s}\""),
        };
        let shown = format!("`{}: {written}`", v.property);
        // A custom property's value is the token itself; `var(--…)` reads one.
        if v.property.starts_with("--") || v.value.as_str().contains("var(--") {
            return Vec::new();
        }
        // An attribute's colour only: see `StyleValue::attribute`.
        let judged = !v.attribute;
        self.found(
            &shown,
            judged && v.property == "zIndex" && numeric(&v.value),
            judged && self.is_size(&v.property) && self.hand_typed_size(&v.value),
            matches!(v.value, Literal::String(_)) && is_colour(v.value.as_str()),
        )
    }

    /// What to say of the value `shown`; a stacking order is no size as well.
    pub fn found(&self, shown: &str, order: bool, size: bool, colour: bool) -> Vec<Found> {
        let mut out = Vec::new();
        let mut add = |kind, said: &str| out.push(Found { kind, shown: shown.to_owned(), said: said.to_owned() });
        if order {
            add("z-index", "a stacking order chosen by hand; take it from one shared z-index scale");
        } else if size {
            add("size", "a size typed by hand; take it from the spacing and type scale (a token)");
        }
        if colour {
            add("colour", "a colour typed by hand; take it from the theme's colour tokens");
        }
        out.retain(|f| !self.ignore.iter().any(|k| k == f.kind));
        out
    }

    pub fn is_size(&self, property: &str) -> bool {
        self.sizes.iter().any(|p| wildcard(p, property))
    }

    pub fn allowed(&self, part: &str) -> bool {
        let same =
            |a: &String| a == part || a.parse::<f64>().ok().zip(part.parse::<f64>().ok()).is_some_and(|(x, y)| x == y);
        self.allow.iter().any(same)
    }

    /// `0px` where `0` is allowed: `env(…, 0px)` and `calc(…)` need the unit.
    pub fn allowed_zero(&self, length: &str) -> bool {
        let number = length.trim_end_matches(|c: char| c.is_ascii_alphabetic());
        number.parse::<f64>() == Ok(0.0) && self.allowed("0")
    }

    fn hand_typed_size(&self, value: &Literal) -> bool {
        let whole = value.as_str().trim();
        if self.allowed(whole) {
            return false;
        }
        match value {
            Literal::Number(_) => true,
            // `"8px 12px"`, `"calc(100% - 24px)"`: any part that is a length off the scale.
            Literal::String(s) => s.split(|c: char| c.is_whitespace() || ",()/*".contains(c)).any(|part| {
                let length = is_length(part) && !self.allowed(part);
                length || (!self.percentages && is_percentage(part))
            }),
        }
    }
}

pub fn is_colour(value: &str) -> bool {
    matches(&COLOUR, value)
}

pub fn is_length(part: &str) -> bool {
    matches(&LENGTH, part)
}

pub fn is_percentage(part: &str) -> bool {
    matches(&PERCENT, part)
}

fn numeric(value: &Literal) -> bool {
    match value {
        Literal::Number(_) => true,
        Literal::String(s) => s.trim().parse::<f64>().is_ok(),
    }
}

fn matches(re: &LazyLock<Option<Regex>>, s: &str) -> bool {
    re.as_ref().is_some_and(|r| r.is_match(s))
}

/// `padding*` matches `padding` and `paddingTop`; `border*Radius` matches
/// `borderTopLeftRadius`. `*` is the only special character.
pub fn wildcard(pattern: &str, name: &str) -> bool {
    let mut parts = pattern.split('*');
    let first = parts.next().unwrap_or_default();
    let Some(mut rest) = name.strip_prefix(first) else { return false };
    let parts: Vec<&str> = parts.collect();
    let Some((last, middle)) = parts.split_last() else { return rest.is_empty() };
    for part in middle {
        match rest.find(part) {
            Some(i) => rest = rest.get(i + part.len()..).unwrap_or_default(),
            None => return false,
        }
    }
    rest.ends_with(last)
}
