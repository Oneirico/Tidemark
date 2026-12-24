//! One file's branch sites, tables and lookups, read from its tree.
use std::collections::{BTreeMap, BTreeSet, HashMap};

use tree_sitter::{Node, Tree};

use crate::checks::context::SourceFile;
use crate::lang::dispatch::Dispatch;
use crate::lang::functions::functions_of;
use crate::lang::{Pack, captures};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// A scope comparing one subject with several tags.
    Branch,
    /// A literal keyed by tags.
    Table,
}

#[derive(Clone, Debug)]
pub struct Site {
    pub file: String,
    /// The subject's last name (`kind` for `a.kind`); "table" for a table.
    pub name: String,
    pub form: Form,
    pub values: BTreeSet<String>,
    /// 1-based.
    pub line: u32,
    /// A new tag fails the build here (`Dispatch::exhaustive`): the place is
    /// part of the vocabulary, and none of its cost.
    pub exhaustive: bool,
}

/// What one file holds.
#[derive(Default)]
pub struct Found {
    /// Scopes comparing a subject with `arms` or more tags.
    pub sites: Vec<Site>,
    /// Two tags and an `else`: counted only inside a vocabulary others establish.
    pub weak: Vec<Site>,
    pub tables: Vec<Site>,
    /// Lookups keyed by a subject: its last name → how many.
    pub lookups: BTreeMap<String, usize>,
}

/// `a.b.kind` → `kind`: one union is reached as `a.kind`, `kind` and `x.kind` alike.
fn last_name(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or(name)
}

/// A one-letter name is a loop's local and an ALL_CAPS one a constant:
/// neither is a discriminator anyone else shares.
fn shared(name: &str, ignore: &BTreeSet<String>) -> bool {
    let constant = name.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_');
    !ignore.contains(name) && name.chars().count() >= 2 && !constant
}

fn line_of(node: &Node) -> u32 {
    u32::try_from(node.start_position().row.saturating_add(1)).unwrap_or(u32::MAX)
}

/// The scope a byte sits in: the innermost function holding it, or the top level.
fn scopes(pack: &Pack, tree: &Tree, text: &str) -> impl Fn(usize) -> Option<usize> {
    let spans: Vec<(usize, usize)> =
        functions_of(pack, tree, text).iter().map(|f| (f.span.start_byte, f.span.end_byte)).collect();
    move |at| {
        spans
            .iter()
            .enumerate()
            .filter(|(_, (from, to))| *from <= at && at < *to)
            .min_by_key(|(_, (from, to))| to.saturating_sub(*from))
            .map(|(i, _)| i)
    }
}

pub fn sites_in(file: &SourceFile, d: &Dispatch, ignore: &BTreeSet<String>, arms: usize) -> Found {
    let Some(tree) = file.parsed().tree.as_ref() else { return Found::default() };
    let (pack, text) = (file.pack, file.text.as_str());
    let scope_of = scopes(pack, tree, text);
    let checked = |node: Node| d.exhaustive.is_some_and(|f| f(node, text));
    let mut by_scope: HashMap<(Option<usize>, String), Site> = HashMap::new();
    let mut order = Vec::new();
    for m in captures(pack, &file.rel, tree, text, d.branches) {
        let (Some(subject), Some(tag)) = (m.get("subject"), m.get("tag")) else { continue };
        let Some(full) = (d.subject)(subject, text) else { continue };
        let Some(value) = (d.tag)(tag, text) else { continue };
        let name = last_name(&full);
        if !shared(name, ignore) {
            continue;
        }
        let key = (scope_of(subject.start_byte()), name.to_owned());
        let line = line_of(&subject);
        let site = by_scope.entry(key.clone()).or_insert_with(|| {
            order.push(key);
            Site {
                file: file.rel.clone(),
                name: name.to_owned(),
                form: Form::Branch,
                values: BTreeSet::new(),
                line,
                exhaustive: true,
            }
        });
        site.values.insert(value);
        site.line = site.line.min(line);
        // One comparison nothing checks is one that can miss the new tag.
        site.exhaustive &= checked(tag);
    }
    let all: Vec<Site> = order.iter().filter_map(|k| by_scope.remove(k)).collect();
    let (sites, rest): (Vec<Site>, Vec<Site>) = all.into_iter().partition(|s| s.values.len() >= arms);
    Found {
        sites,
        weak: rest.into_iter().filter(|s| s.values.len() >= 2).collect(),
        tables: tables(file, tree, d, arms),
        lookups: lookups(file, tree, d),
    }
}

/// Per-member tables: literals with `arms` or more tag keys, two thirds of
/// whose values have one shape (strings, handlers, …): what each member maps
/// to. A record, whose values are names and calls of every kind, is not one;
/// nor is a literal giving two members one value (`select: { id: true,
/// name: true }`, a row whose name is its label): those keys are facets of
/// one thing, not members each mapped to its own (#111).
fn tables(file: &SourceFile, tree: &Tree, d: &Dispatch, arms: usize) -> Vec<Site> {
    let Some(query) = d.tables else { return Vec::new() };
    let text = file.text.as_str();
    let mut out = Vec::new();
    for m in captures(file.pack, &file.rel, tree, text, query) {
        let Some(table) = m.get("table") else { continue };
        let entries = (d.entries)(table, text);
        let keys: BTreeSet<String> = entries.iter().map(|e| e.key.clone()).collect();
        let mut shapes = HashMap::new();
        for shape in entries.iter().filter_map(|e| e.shape) {
            *shapes.entry(shape).or_insert(0usize) += 1;
        }
        let most = shapes.values().copied().max().unwrap_or(0);
        let values: Vec<&str> = entries.iter().filter_map(|e| e.value.as_deref()).collect();
        let distinct = values.iter().collect::<BTreeSet<_>>().len() == values.len();
        if keys.len() >= arms && distinct && most.saturating_mul(3) >= keys.len().saturating_mul(2) {
            let (file, line) = (file.rel.clone(), line_of(&table));
            let exhaustive = d.exhaustive.is_some_and(|f| f(table, text));
            out.push(Site { file, name: "table".to_owned(), form: Form::Table, values: keys, line, exhaustive });
        }
    }
    out
}

fn lookups(file: &SourceFile, tree: &Tree, d: &Dispatch) -> BTreeMap<String, usize> {
    let text = file.text.as_str();
    let mut out = BTreeMap::new();
    for m in captures(file.pack, &file.rel, tree, text, d.lookups) {
        if let Some(name) = m.get("subject").and_then(|s| (d.subject)(s, text)) {
            *out.entry(last_name(&name).to_owned()).or_insert(0) += 1;
        }
    }
    out
}
