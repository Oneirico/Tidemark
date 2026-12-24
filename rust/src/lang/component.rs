//! The scripts of a component file (`.astro`, `.svelte`, `.vue`; #150), as
//! the JavaScript pack reads them: the file with everything else blanked, so
//! every position is still the file's (ADR-0010).
//!
//! An Astro file's scripts are its frontmatter and `<script>` blocks; the
//! others' are their `<script>` blocks, `setup` and `module` included. They
//! are read as one text, which is what they are in Svelte and Vue, and close
//! enough in Astro. One that is not JavaScript (`application/ld+json`) is
//! markup, and so is an expression in the markup: neither is read.
use std::ops::Range;

use super::markup::{self, Block, Markup};

/// A component's scripts. Both texts are as long as the file, byte for byte,
/// and break lines where it does.
pub struct Scripts {
    /// What the checks read.
    pub text: String,
    /// What the grammar reads: the same, with a `;` after each script, so
    /// that the last statement of one never runs on into the next.
    pub joined: String,
    /// The extension whose grammar the scripts are written in.
    pub dialect: &'static str,
}

fn markup_of(path: &str) -> Option<Markup> {
    Markup::of(super::extension(path)?.trim_start_matches('.'))
}

/// Whether `path` is a component: named with its extension wherever it is
/// imported, and used by its markup or a router too, not by imports alone.
pub fn is_component(path: &str) -> bool {
    markup_of(path).is_some()
}

/// Whether `name` is the one a framework gives the properties of every
/// component: it says nothing of what the record is.
pub fn is_own_props(path: &str, name: &str) -> bool {
    name == "Props" && is_component(path)
}

/// The scripts of the component at `path`; None for any other file.
pub fn scripts(path: &str, text: &str) -> Option<Scripts> {
    let markup = markup_of(path)?;
    let mut kept = Kept { from: text.as_bytes(), text: blanked(text), ends: Vec::new() };
    let mut dialect = if markup == Markup::Astro { ".ts" } else { ".js" };
    if markup == Markup::Astro
        && let Some(front) = markup::fence(text)
    {
        kept.keep(front);
    }
    for block in markup::blocks(text, markup).into_iter().filter(|b| b.script) {
        let attributes = attributes(text, &block);
        let value = |name: &str| attributes.iter().find(|(n, _)| *n == name).map(|(_, v)| v.clone());
        let written = |name: &str| value(name).and_then(|v| text.get(v)).unwrap_or_default();
        if !is_javascript(written("type"), written("lang")) {
            continue;
        }
        if let Some(src) = value("src") {
            // A browser ignores what a `<script src>` holds.
            let bundled = markup != Markup::Svelte && value("is:inline").is_none();
            if bundled && text.get(src.clone()).is_some_and(|s| s.starts_with("./") || s.starts_with("../")) {
                kept.import(block.open, src);
            }
            continue;
        }
        dialect = wider(dialect, written("lang"));
        kept.keep(block.body);
    }
    let joined = kept.joined();
    Some(Scripts { text: String::from_utf8(kept.text).ok()?, joined: String::from_utf8(joined).ok()?, dialect })
}

/// Spaces for every byte but those that end a line.
fn blanked(text: &str) -> Vec<u8> {
    text.bytes().map(|b| if matches!(b, b'\n' | b'\r') { b } else { b' ' }).collect()
}

struct Kept<'t> {
    from: &'t [u8],
    text: Vec<u8>,
    /// Just past each script.
    ends: Vec<usize>,
}

impl Kept<'_> {
    fn keep(&mut self, range: Range<usize>) {
        self.ends.push(range.end);
        if let (Some(to), Some(from)) = (self.text.get_mut(range.clone()), self.from.get(range)) {
            to.copy_from_slice(from);
        }
    }

    /// `<script src="./x.ts">` is bundled as `import "./x.ts"` is, so it is
    /// written as one, in its place: the quotes are the attribute's own.
    fn import(&mut self, open: usize, src: Range<usize>) {
        const IMPORT: &[u8] = b"import";
        let quoted = src.start.saturating_sub(1)..src.end + 1;
        let quote = |at: usize| self.from.get(at).filter(|b| matches!(b, b'"' | b'\''));
        if quote(quoted.start).is_none() || quote(quoted.start) != quote(src.end) {
            return;
        }
        if let Some(to) = self.text.get_mut(open..open + IMPORT.len()) {
            to.copy_from_slice(IMPORT);
        }
        self.keep(quoted);
    }

    fn joined(&self) -> Vec<u8> {
        let mut out = self.text.clone();
        for end in &self.ends {
            if let Some(b) = out.get_mut(*end).filter(|b| **b == b' ') {
                *b = b';';
            }
        }
        out
    }
}

/// Whether a `<script>` of this `type` and `lang` ("" for neither) is
/// JavaScript or TypeScript: not data, an import map or a template.
fn is_javascript(kind: &str, lang: &str) -> bool {
    let kind = kind.to_ascii_lowercase();
    // Partytown runs its scripts in a worker; they are JavaScript.
    let kinds = ["", "module", "ts", "text/partytown"];
    let script = kind.split_once('/').is_some_and(|(_, s)| ["javascript", "ecmascript", "typescript"].contains(&s));
    (script || kinds.contains(&kind.as_str()))
        && ["", "js", "javascript", "ts", "typescript", "jsx", "tsx"].contains(&lang)
}

/// The dialect that reads what `dialect` does and a script in `lang` too.
fn wider(dialect: &'static str, lang: &str) -> &'static str {
    match (dialect, lang) {
        (".tsx", _) | (_, "tsx") | (".ts", "jsx") => ".tsx",
        (".ts", _) | (_, "ts" | "typescript") => ".ts",
        _ => dialect,
    }
}

/// Each attribute of a tag: its name, and where its value is (empty for one
/// that has none).
fn attributes<'t>(text: &'t str, block: &Block) -> Vec<(&'t str, Range<usize>)> {
    let mut out = Vec::new();
    let mut at = block.attributes.start;
    let end = block.attributes.end.saturating_sub(1);
    let blank = |c: char| c.is_whitespace() || c == '/';
    while let Some(rest) = text.get(at..end).map(|r| r.trim_start_matches(blank)).filter(|r| !r.is_empty()) {
        let start = end - rest.len();
        let name = rest.split(|c: char| blank(c) || c == '=').next().unwrap_or_default();
        let after = rest.get(name.len()..).unwrap_or_default().trim_start();
        at = start + name.len().max(1);
        let mut value = at..at;
        if let Some(given) = after.strip_prefix('=').map(str::trim_start) {
            let from = end - given.len();
            value = match given.chars().next().filter(|c| matches!(c, '"' | '\'')) {
                Some(q) => from + 1..given.get(1..).and_then(|g| g.find(q)).map_or(end, |i| from + 1 + i),
                None => from..given.find(char::is_whitespace).map_or(end, |i| from + i),
            };
            at = value.end + usize::from(value.start > from);
        }
        out.push((name, value));
    }
    out
}

#[cfg(test)]
mod tests;
