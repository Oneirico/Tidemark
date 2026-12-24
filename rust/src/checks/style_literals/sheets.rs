//! Which of a stylesheet's declarations is typed by hand: the same kinds and
//! settings as a style object's, over values CSS writes differently.
use super::rules::{Found, Rules, is_colour, is_length, is_percentage};
use crate::lang::styles::camel;
use crate::lang::stylesheet::Declaration;

/// How much of a value a message shows: a gradient can run to many lines.
const SHOWN: usize = 60;

impl Rules {
    /// One finding a kind, however many of a shorthand's parts are typed by
    /// hand: `padding: 4px 8px` is one choice, as `"4px 8px"` is in an object.
    pub fn judge_declaration(&self, d: &Declaration) -> Vec<Found> {
        // `--space-2: 8px` is the token being defined.
        if d.property.starts_with("--") {
            return Vec::new();
        }
        let property = camel(&d.property);
        let parts: Vec<&str> = parts(&d.value).into_iter().filter(|p| !reads_token(p)).collect();
        let order = property == "zIndex" && parts.iter().any(|p| p.parse::<f64>().is_ok());
        let size = self.is_size(&property) && parts.iter().any(|p| self.sized(p));
        // A mask's colour is how much shows through, never one that is seen.
        let mask = d.property.trim_start_matches("-webkit-").starts_with("mask");
        self.found(&shown(d), order, size, !mask && parts.iter().any(|p| is_colour(p)))
    }

    /// Whether one part of a value is a size typed by hand, or a call given one.
    fn sized(&self, part: &str) -> bool {
        // Only `line-height` takes a number without a unit; one inside a call
        // is a factor (`calc(100% / 3)`), not a size.
        if part.parse::<f64>().is_ok() {
            return !self.allowed(part);
        }
        part.split(|c: char| c.is_whitespace() || ",()/*".contains(c)).any(|p| {
            let length = is_length(p) && p.parse::<f64>().is_err() && !self.allowed(p) && !self.allowed_zero(p);
            length || (!self.percentages && is_percentage(p) && !self.allowed(p))
        })
    }

    /// `0px` where `0` is allowed: `env(…, 0px)` and `calc(…)` need the unit.
    fn allowed_zero(&self, length: &str) -> bool {
        let number = length.trim_end_matches(|c: char| c.is_ascii_alphabetic());
        number.parse::<f64>() == Ok(0.0) && self.allowed("0")
    }
}

/// The parts of a value: apart at each space, comma or `/` outside brackets,
/// so a call (`calc(…)`, `rgb(…)`) is one part.
fn parts(value: &str) -> Vec<&str> {
    let mut depth = 0usize;
    let apart = |c: char| {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ => {}
        }
        depth == 0 && (c.is_whitespace() || c == ',' || c == '/')
    };
    value.split(apart).filter(|p| !p.is_empty()).collect()
}

/// `var(--gap)`, and a call that works one out from a token:
/// `calc(var(--gap) - 1px)`, `rgb(var(--ink) / 0.5)`.
fn reads_token(part: &str) -> bool {
    part.to_ascii_lowercase().contains("var(")
}

fn shown(d: &Declaration) -> String {
    let mut value: String = d.value.chars().take(SHOWN).collect();
    if value.len() < d.value.len() {
        value.push('…');
    }
    format!("`{}: {value}`", d.property)
}
