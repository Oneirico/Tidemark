//! Queries over a tree (ADR-0003 §2.2: queries are data). A pack writes a
//! capability's query as text; it is compiled once per grammar and kept for
//! the run.
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use tree_sitter::{Language, Node, Query, QueryCursor, StreamingIterator, Tree};

use super::{Pack, language_of};

/// One match of a query: its pattern's index and its captures, by name.
pub struct Captures<'t> {
    pub pattern: usize,
    pub nodes: Vec<(&'static str, Node<'t>)>,
}

impl<'t> Captures<'t> {
    /// The first node captured as `name`.
    pub fn get(&self, name: &str) -> Option<Node<'t>> {
        self.nodes.iter().find(|(n, _)| *n == name).map(|(_, node)| *node)
    }

    /// Every node captured as `name`, in order.
    pub fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = Node<'t>> + 'a {
        self.nodes.iter().filter(move |(n, _)| *n == name).map(|(_, node)| *node)
    }
}

/// The source of `node`.
pub fn text_of<'s>(node: &Node, text: &'s str) -> &'s str {
    text.get(node.byte_range()).unwrap_or_default()
}

type Cache = Mutex<HashMap<(usize, Language), Option<&'static Query>>>;

/// `src` compiled for `language`. `None` when it does
/// not compile there: a pack's tests compile every query on every grammar
/// (`compile`), so that is a bug caught in CI, never a silent pass at run time.
fn compiled(language: &Language, src: &'static str) -> Option<&'static Query> {
    static CACHE: OnceLock<Cache> = OnceLock::new();
    let key = (src.as_ptr() as usize, language.clone());
    let mut cache = CACHE.get_or_init(Cache::default).lock().ok()?;
    *cache.entry(key).or_insert_with(|| {
        // Kept for the run: one per (query, grammar), a handful in all.
        Query::new(language, src).ok().map(|q| &*Box::leak(Box::new(q)))
    })
}

/// Compile `src` for the grammar of `path`, with the error: for the packs' tests.
pub fn compile(pack: &Pack, path: &str, src: &str) -> Result<(), String> {
    let language = language_of(pack, path).ok_or_else(|| format!("{path}: no grammar"))?;
    Query::new(&language, src).map(|_| ()).map_err(|e| format!("{path}: {e}"))
}

/// Every match of `src` in `tree` (the file at `path`, with source `text`),
/// in order. Predicates (`#eq?`, `#match?`) are applied. The query is compiled
/// for the grammar the tree was parsed with, which a component's path does not say.
pub fn captures<'t>(_pack: &Pack, _path: &str, tree: &'t Tree, text: &str, src: &'static str) -> Vec<Captures<'t>> {
    let Some(query) = compiled(&tree.language(), src) else { return Vec::new() };
    let names = query.capture_names();
    let mut cursor = QueryCursor::new();
    let mut matches = cursor.matches(query, tree.root_node(), text.as_bytes());
    let mut out = Vec::new();
    while let Some(m) = matches.next() {
        let nodes = m
            .captures()
            .iter()
            .filter_map(|c| names.get(usize::try_from(c.index).ok()?).map(|n| (*n, c.node)))
            .collect();
        out.push(Captures { pattern: m.pattern_index, nodes });
    }
    out
}
