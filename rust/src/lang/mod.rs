//! Language packs (ADR-0003 §2.2): a tree-sitter grammar per language and the
//! queries checks need. The bottom layer: imports nothing of Tidemark's.
use std::ops::ControlFlow;
use std::time::{Duration, Instant};

use tree_sitter::{Language, Node, ParseOptions, ParseState, Parser, Tree};

pub mod caps;
pub mod classes;
pub mod component;
pub mod dispatch;
pub mod functions;
pub mod gates;
pub mod health;
pub mod jsonc;
pub mod literals;
pub mod markdown;
mod markup;
pub mod mcp;
pub mod modules;
pub mod mounts;
pub mod mutation;
pub mod packages;
mod query;
pub mod records;
pub mod routes;
pub mod seams;
pub mod shape;
pub mod styles;
pub mod stylesheet;
pub mod testing;
pub mod text;

mod bash;
mod go;
mod javascript;
mod julia;
mod python;
mod rust;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_js_forms;

pub use caps::Caps;
pub use query::{Captures, captures, compile, text_of};

/// One language.
pub struct Pack {
    pub id: &'static str,
    /// With the dot: ".ts".
    pub extensions: &'static [&'static str],
    /// The words a Markdown fence names the language with: ```` ```bash ````.
    pub fences: &'static [&'static str],
    /// The grammar for an extension of this pack.
    grammar: fn(&str) -> Option<Language>,
    /// Whether a node is not code (a comment, a docstring): blanked from `code()`.
    comment: fn(&Node) -> bool,
    /// The text the grammar reads in place of the file at a path, when the
    /// language is a dialect the grammar does not know (bats' `@test`). Byte
    /// for byte as long, line for line as the file, so every position in the
    /// tree is still the file's and every node's text is read from the file.
    prepare: fn(&str, &str) -> Option<String>,
    /// What the checks may ask of this language; a check skips a file whose
    /// pack lacks the capability it needs.
    pub caps: Caps,
}

/// A byte range of the source, with its 0-based start and end lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub start_byte: usize,
    pub end_byte: usize,
    pub start_line: usize,
    pub end_line: usize,
}

impl Span {
    pub fn of(node: &Node) -> Span {
        Span {
            start_byte: node.start_byte(),
            end_byte: node.end_byte(),
            start_line: node.start_position().row,
            end_line: node.end_position().row,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParseProblem {
    /// tree-sitter recovered with an ERROR node.
    Error,
    /// tree-sitter inserted a MISSING node.
    Missing,
}

/// Why a file could not be trusted, at its first 1-based line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseIssue {
    pub problem: ParseProblem,
    pub line: u32,
}

pub struct Parsed {
    /// None when the parse ran out of budget (or the grammar could not be loaded).
    pub tree: Option<tree_sitter::Tree>,
    /// In source order.
    pub issues: Vec<ParseIssue>,
    pub timed_out: bool,
    /// Every comment, in source order.
    pub comments: Vec<Span>,
}

pub use bash::BASH;
pub use go::GO;
pub use javascript::JAVASCRIPT;
pub use julia::JULIA;
pub use python::PYTHON;
pub use rust::RUST;

static PACKS: [&Pack; 6] = [&JAVASCRIPT, &PYTHON, &JULIA, &BASH, &RUST, &GO];

/// For a pack whose grammar reads every file as written.
fn as_written(_path: &str, _text: &str) -> Option<String> {
    None
}

/// Every pack.
pub fn packs() -> &'static [&'static Pack] {
    &PACKS
}

fn extension(path: &str) -> Option<&str> {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.rfind('.').and_then(|i| name.get(i..))
}

/// The pack for a path, by its extension.
pub fn pack_of(path: &str) -> Option<&'static Pack> {
    let ext = extension(path)?;
    packs().iter().copied().find(|p| p.extensions.contains(&ext))
}

/// The pack a Markdown fence's info string names, by its first word.
pub fn pack_of_fence(info: &str) -> Option<&'static Pack> {
    let word = info.split(|c: char| c.is_whitespace() || c == ',' || c == '{').next()?.to_ascii_lowercase();
    packs().iter().copied().find(|p| p.fences.contains(&word.as_str()))
}

/// `rel` without the extension an import may leave out: a component's stays,
/// as a file beside it may have its name without it (`Card.astro`, `Card.ts`).
pub fn without_extension<'p>(pack: &Pack, rel: &'p str) -> &'p str {
    let own = pack.extensions.iter().filter(|_| !component::is_component(rel));
    own.into_iter().find_map(|e| rel.strip_suffix(*e)).unwrap_or(rel)
}

/// The grammar `path` is parsed with: its extension's, or the pack's first.
fn language_of(pack: &Pack, path: &str) -> Option<Language> {
    let ext = extension(path).unwrap_or_default();
    // A path the pack claims without a grammar of its own reads as the pack's
    // first extension, rather than going unparsed.
    let first = pack.extensions.first().copied().unwrap_or_default();
    (pack.grammar)(ext).or_else(|| (pack.grammar)(first))
}

/// Parse `text` (the file at `path`, whose extension picks the grammar; a
/// component's scripts, in the one they are written in).
pub fn parse(pack: &Pack, path: &str, text: &str, budget: Duration) -> Parsed {
    match parse_tree(pack, path, text, budget) {
        Outcome::Tree(tree) => {
            let (issues, comments) = walk(&tree, pack.comment);
            Parsed { tree: Some(tree), issues, timed_out: false, comments }
        }
        Outcome::TimedOut => Parsed { tree: None, issues: Vec::new(), timed_out: true, comments: Vec::new() },
        // Not a property of the file but of this build (a grammar the runtime
        // refuses); still not a pass, so it surfaces as a problem at line 0.
        Outcome::NoGrammar => {
            let issues = vec![ParseIssue { problem: ParseProblem::Error, line: 0 }];
            Parsed { tree: None, issues, timed_out: false, comments: Vec::new() }
        }
    }
}

enum Outcome {
    Tree(Tree),
    TimedOut,
    NoGrammar,
}

fn parse_tree(pack: &Pack, path: &str, text: &str, budget: Duration) -> Outcome {
    let scripts = component::scripts(path, text);
    let (path, text) = scripts.as_ref().map_or((path, text), |s| (s.dialect, s.joined.as_str()));
    let Some(language) = language_of(pack, path) else {
        return Outcome::NoGrammar;
    };
    let mut parser = Parser::new();
    if parser.set_language(&language).is_err() {
        return Outcome::NoGrammar;
    }
    // tree-sitter's lexer reads a NUL byte as the end of input, but NUL is a
    // valid character inside a string or template; read as a space, which is
    // one byte too, so every position in the tree still matches the file.
    let prepared = (pack.prepare)(path, text).filter(|p| p.len() == text.len());
    let text = prepared.as_deref().unwrap_or(text);
    let spaced;
    let bytes = if text.contains('\0') {
        spaced = text.replace('\0', " ");
        spaced.as_bytes()
    } else {
        text.as_bytes()
    };
    let deadline = Instant::now().checked_add(budget);
    // tree-sitter calls back every few hundred operations; returning Break
    // abandons the parse, which `parse_with_options` reports as None.
    let mut progress = |_: &ParseState| match deadline {
        Some(d) if Instant::now() >= d => ControlFlow::Break(()),
        _ => ControlFlow::Continue(()),
    };
    let options = ParseOptions::new().progress_callback(&mut progress);
    let mut read = |at: usize, _| bytes.get(at..).unwrap_or_default();
    parser.parse_with_options(&mut read, None, Some(options)).map_or(Outcome::TimedOut, Outcome::Tree)
}

fn line_of(row: usize) -> u32 {
    u32::try_from(row.saturating_add(1)).unwrap_or(u32::MAX)
}

/// One pre-order pass: problems and comments both come out in source order.
fn walk(tree: &Tree, comment: fn(&Node) -> bool) -> (Vec<ParseIssue>, Vec<Span>) {
    let mut issues = Vec::new();
    let mut comments = Vec::new();
    let mut cursor = tree.walk();
    loop {
        let node: Node = cursor.node();
        if node.is_error() {
            issues.push(ParseIssue { problem: ParseProblem::Error, line: line_of(node.start_position().row) });
        } else if node.is_missing() {
            issues.push(ParseIssue { problem: ParseProblem::Missing, line: line_of(node.start_position().row) });
        } else if comment(&node) {
            comments.push(Span::of(&node));
        }
        // Subtrees without errors still hold comments, so every node is visited.
        if cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return (issues, comments);
            }
        }
    }
}

/// `raw` lines with every character inside a comment replaced by one space,
/// so the columns of what remains are those of the source.
pub fn blank_comments(raw: &[String], comments: &[Span]) -> Vec<String> {
    let mut out = Vec::with_capacity(raw.len());
    let mut start = 0usize;
    // Comments are in order and disjoint: skip those that end before a line.
    let mut first = 0usize;
    for line in raw {
        let end = start.saturating_add(line.len());
        while comments.get(first).is_some_and(|c| c.end_byte <= start) {
            first += 1;
        }
        let here: Vec<&Span> =
            comments.get(first..).unwrap_or_default().iter().take_while(|c| c.start_byte < end).collect();
        if here.is_empty() {
            out.push(line.clone());
        } else {
            let inside = |at: usize| here.iter().any(|c| c.start_byte <= at && at < c.end_byte);
            out.push(line.char_indices().map(|(i, ch)| if inside(start + i) { ' ' } else { ch }).collect());
        }
        // `raw` is the text split on '\n': the separator is one byte.
        start = end.saturating_add(1);
    }
    out
}
