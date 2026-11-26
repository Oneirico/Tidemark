//! Language packs (ADR-0003 §2.2): a tree-sitter grammar per language and the
//! queries checks need. The bottom layer: imports nothing of Tidemark's.
//! STUB: the lang agent fills this in; the signatures are the contract.
use std::time::Duration;

/// One language.
pub struct Pack {
    pub id: &'static str,
    /// With the dot: ".ts".
    pub extensions: &'static [&'static str],
}

/// A byte range of the source, with its 0-based start and end lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub start_byte: usize,
    pub end_byte: usize,
    pub start_line: usize,
    pub end_line: usize,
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

pub static JAVASCRIPT: Pack = Pack {
    id: "javascript",
    extensions: &[".ts", ".tsx", ".js", ".jsx", ".mjs", ".cjs", ".mts", ".cts"],
};

static PACKS: [&Pack; 1] = [&JAVASCRIPT];

/// Every pack.
pub fn packs() -> &'static [&'static Pack] {
    &PACKS
}

/// The pack for a path, by its extension.
pub fn pack_of(path: &str) -> Option<&'static Pack> {
    let name = path.rsplit('/').next().unwrap_or(path);
    let ext = name.rfind('.').and_then(|i| name.get(i..))?;
    packs().iter().copied().find(|p| p.extensions.contains(&ext))
}

/// Parse `text` (the file at `path`, whose extension picks the grammar).
pub fn parse(_pack: &Pack, _path: &str, _text: &str, _budget: Duration) -> Parsed {
    Parsed { tree: None, issues: Vec::new(), timed_out: false, comments: Vec::new() }
}

/// `raw` lines with every byte inside a comment replaced by a space.
pub fn blank_comments(raw: &[String], _comments: &[Span]) -> Vec<String> {
    raw.to_vec()
}
