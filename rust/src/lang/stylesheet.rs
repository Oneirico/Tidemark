//! Stylesheets, as `style-literals` asks for them (#141): the declarations of
//! a `.css` file, or of the `<style>` blocks of a page or component (`.html`,
//! `.astro`, `.svelte`, `.vue`). A hand-written reader beside the packs, as
//! `markdown.rs` is (ADR-0009): no functions, imports or tests to ask for,
//! so no code check sees one. A component's scripts are the JavaScript
//! pack's, beside this (`component.rs`).
//!
//! What a browser would not read as a style is left out: comments, what a
//! string or a `url(…)` holds, selectors, an at-rule's own condition, and the
//! descriptors of `@font-face` and its like, where `var()` does not work.
//! Every text is a stylesheet: there is nothing to fail, and one pass over it.
//! CSS in a string of code (#151) is `embedded`'s.
//! `.scss`, `.sass` and `.less`, and a `<style lang="scss">`, are not read:
//! their variables, maps and arithmetic are a language this does not know.
use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

use crate::lang::Span;
use crate::lang::markup::{self, Markup};
use css::Dialect;

mod css;
pub mod embedded;
pub mod imports;
pub mod names;

/// What stands, a byte for a byte, for what a template string works out as the
/// code runs (`${space}`): in a value, that it is not one typed by hand.
pub const BUILT: char = '\u{1}';

/// `padding: 4px 8px`, in a rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Declaration {
    /// As written, in lower case: `padding-top`. A custom property keeps its case.
    pub property: String,
    /// On one line, without comments or `!important`, each string emptied
    /// (`""`) and each `url(…)`: neither holds a value of the style.
    pub value: String,
    /// 0-based: where the property is written.
    pub row: usize,
    /// In a rule for the whole page (`:root`, `html`, `body`, `:host`, or
    /// Tailwind's `@theme`) that no condition holds back: where a token has
    /// the value it has before a theme or a component changes it.
    pub base: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sheet {
    pub declarations: Vec<Declaration>,
    /// In order: what `blank_comments` takes.
    pub comments: Vec<Span>,
}

/// What a page or component may write a `<style>` block in.
const MARKUP: &[&str] = &["html", "astro", "svelte", "vue"];

/// The attributes that say a block is in another language.
static LANGUAGE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r#"(?i)(?:^|\s)(?:lang|type)\s*=\s*["']?([\w/+.-]*)"#).ok());

/// Whether `path` is a page or component: a custom property in its `<style>`
/// is its own.
pub fn is_markup(path: &str) -> bool {
    MARKUP.contains(&extension(path).as_str())
}

/// Whether `path` is a whole page, which has the styles it links and no other.
pub fn is_page(path: &str) -> bool {
    extension(path) == "html"
}

/// Whether `path` is one `read` reads. A minified sheet is written by a tool.
pub fn is_stylesheet(path: &str) -> bool {
    let ext = extension(path);
    (ext == "css" && !path.to_ascii_lowercase().ends_with(".min.css")) || MARKUP.contains(&ext.as_str())
}

pub fn read(path: &str, text: &str) -> Sheet {
    let mut sheet = Sheet::default();
    let ext = extension(path);
    if ext == "css" {
        css::read(text, 0..text.len(), 0, Dialect::Browser, &mut sheet);
        return sheet;
    }
    blocks(text, 0, style_blocks(text, Markup::of(&ext).unwrap_or(Markup::Page)), &mut sheet);
    sheet
}

/// What each `<style>` block of CSS in `text` holds.
fn style_blocks(text: &str, markup: Markup) -> Vec<Range<usize>> {
    let css = |b: &markup::Block| !b.script && text.get(b.attributes.clone()).is_some_and(is_css);
    markup::blocks(text, markup).into_iter().filter(css).map(|b| b.body).collect()
}

/// Adds what `text`, whose first line is `row`, declares in each of `blocks`.
fn blocks(text: &str, mut row: usize, blocks: Vec<Range<usize>>, sheet: &mut Sheet) {
    let mut at = 0;
    for block in blocks {
        row += newlines(text.get(at..block.start).unwrap_or_default());
        at = block.start;
        css::read(text, block, row, Dialect::Browser, sheet);
    }
}

/// CSS unless it says otherwise. PostCSS is CSS that a build step reads again.
fn is_css(attributes: &str) -> bool {
    let Some(language) = LANGUAGE.as_ref() else { return true };
    language
        .captures_iter(attributes)
        .filter_map(|c| c.get(1))
        .all(|l| ["", "css", "postcss", "text/css"].iter().any(|css| css.eq_ignore_ascii_case(l.as_str())))
}

/// The parts of a value: apart at each space, comma or `/` outside brackets,
/// so a call (`calc(…)`, `rgb(…)`) is one part.
pub fn parts(value: &str) -> Vec<&str> {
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

fn extension(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.rsplit_once('.').map(|(_, ext)| ext.to_ascii_lowercase()).unwrap_or_default()
}

fn newlines(text: &str) -> usize {
    text.matches('\n').count()
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_names;
