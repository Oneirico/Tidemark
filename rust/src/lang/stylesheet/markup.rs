//! Where the `<style>` blocks of a page or component are. Not an HTML parser:
//! it knows what can hold the text `<style>` without being one (a comment, a
//! script, an Astro file's own script between `---` lines), and where a tag ends.
use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

/// The attributes that say a block is in another language.
static LANGUAGE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r#"(?i)(?:^|\s)(?:lang|type)\s*=\s*["']?([\w/+.-]*)"#).ok());

/// The contents of each `<style>` block written in CSS, in order.
pub(super) fn style_blocks(text: &str, fenced: bool) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut at = if fenced { after_fence(text) } else { 0 };
    while let Some(next) = tag(text, at, &mut out) {
        at = next;
    }
    out
}

/// Reads the next `<` at or after `at`; where to go on from, or None when
/// nothing after it can be a block. Each step ends beyond what it looked at,
/// so the whole is one pass.
fn tag(text: &str, at: usize, out: &mut Vec<Range<usize>>) -> Option<usize> {
    let open = at + text.get(at..)?.find('<')?;
    let rest = text.get(open..)?;
    if rest.starts_with("<!--") {
        return Some(open + 4 + rest.get(4..)?.find("-->")? + 3);
    }
    let name = ["style", "script"].into_iter().find(|n| named(rest, 1, n));
    let Some(name) = name else { return Some(open + 1) };
    let attributes = rest.get(1 + name.len()..)?;
    let end = tag_end(attributes)?;
    let start = open + 1 + name.len() + end;
    let attributes = attributes.get(..end)?;
    // `<style src="./a.css" />`: a component's block that is elsewhere.
    if attributes.ends_with("/>") {
        return Some(start);
    }
    let close = closing(text, start, name);
    if name == "style" && is_css(attributes) {
        // A block never closed runs to the end of the file, as a browser has it.
        out.push(start..close.unwrap_or(text.len()));
    }
    close
}

/// Whether `rest` has the tag name `name` at byte `from`, whole.
fn named(rest: &str, from: usize, name: &str) -> bool {
    let end = from + name.len();
    let same = rest.get(from..end).is_some_and(|n| n.eq_ignore_ascii_case(name));
    same && rest.get(end..).is_some_and(|r| r.starts_with(|c: char| c.is_ascii_whitespace() || c == '>' || c == '/'))
}

/// Just past the `>` that ends a tag: not one in a quoted value, or in an
/// expression (`define:vars={{ wide: a > b }}`).
fn tag_end(attributes: &str) -> Option<usize> {
    let mut quote = None;
    let mut braces = 0usize;
    for (i, c) in attributes.char_indices() {
        match (quote, c) {
            (Some(q), _) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'' | '`') => quote = Some(c),
            (None, '{') => braces += 1,
            (None, '}') => braces = braces.saturating_sub(1),
            (None, '>') if braces == 0 => return Some(i + 1),
            _ => {}
        }
    }
    None
}

/// Where `</name` is, at or after `from`.
fn closing(text: &str, from: usize, name: &str) -> Option<usize> {
    let rest = text.get(from..)?;
    rest.match_indices("</").find(|(i, _)| named(rest, i + 2, name)).map(|(i, _)| from + i)
}

/// CSS unless it says otherwise. PostCSS is CSS that a build step reads again.
fn is_css(attributes: &str) -> bool {
    let Some(language) = LANGUAGE.as_ref() else { return true };
    language
        .captures_iter(attributes)
        .filter_map(|c| c.get(1))
        .all(|l| ["", "css", "postcss", "text/css"].iter().any(|css| css.eq_ignore_ascii_case(l.as_str())))
}

/// Past an Astro file's script: from a `---` line at the top to the next one.
fn after_fence(text: &str) -> usize {
    let trimmed = text.trim_start_matches('\u{feff}').trim_start();
    let Some(body) = trimmed.strip_prefix("---") else { return 0 };
    let start = text.len() - body.len();
    body.find("\n---").map_or(0, |i| start + i + 4)
}
