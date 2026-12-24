//! `shapes` (#12): two types written for one role. Callers then convert
//! between them, or pick one at random, and a rule about the role has two
//! places to live. Duplicate-code tools miss it: the fields are in another
//! order, under other docstrings.
//!
//! A record is what a pack's `records` capability reads: a type whose fields
//! are named where it is declared, or a constant listing field names. Two
//! records in one tree, in one language, not in tests, are reported when
//!
//! - `overlap`: both have at least `minFields` fields and their field names
//!   overlap by at least `overlap` (Jaccard: shared over all); names are
//!   compared without case or `_`;
//! - `spelling`: their names stem alike (`Injected`, `Injection`,
//!   `INJECTED_ARGS`; see `stem`), they are in different files, and they
//!   share three fields or more. Two of one name (an `Ask` in each of three
//!   modules) must also overlap by half of `overlap`: one name in two
//!   modules is how most languages scope a name.
//!
//! A list counts only when its name says it lists fields (`*_ARGS`,
//! `*_KEYS`, …); most lists of strings are a vocabulary.
//!
//! A record and what it extends, directly or not, share fields by design
//! and are never a pair; nor are two of one name in one file (a conditional
//! definition), nor a list and a type in one file (the type's fields where
//! the language cannot read them off it).
//!
//! Records are taken in order of file, then line; each is reported once,
//! against the first record it pairs with, at that one's line, keyed by the
//! two names sorted. Two of one name are told apart by the other's file, so
//! a key changes only when one of its pair does (#15).
//!
//! Report-only, as `single-implementation` is: shown and baselined, never
//! gating, unless the repository sets a `ceiling` and holds more than that.
use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde::Deserialize;

use super::context::{Ctx, SourceFile};
use super::fields::ceiling;
use super::finding::{Finding, Severity};
use super::{Check, Output};
use crate::lang::component::is_own_props;
use crate::lang::records::Record;

mod stem;
#[cfg(test)]
mod tests;

pub struct Shapes;

const ID: &str = "shapes";
const DEFAULT_OVERLAP: f64 = 0.7;
const DEFAULT_MIN_FIELDS: usize = 4;
/// Fields two spellings of one name must share: two (`id`, `name`; a page's
/// `params`, `searchParams`) is what unrelated records of one name share.
const SPELLING_SHARED: usize = 3;

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Settings {
    overlap: Option<f64>,
    min_fields: Option<usize>,
    #[serde(default)]
    ignore: Vec<String>,
    ceiling: Option<u64>,
}

fn settings(map: &serde_json::Map<String, serde_json::Value>) -> Result<Settings, String> {
    let s: Settings = serde_json::from_value(serde_json::Value::Object(map.clone())).map_err(|e| e.to_string())?;
    if s.overlap.is_some_and(|o| !(o > 0.0 && o <= 1.0)) {
        return Err("overlap: a share above 0 and at most 1".to_owned());
    }
    if s.min_fields.is_some_and(|m| m < 2) {
        return Err("minFields: at least 2 — one shared field is no shape".to_owned());
    }
    Ok(s)
}

impl Check for Shapes {
    fn id(&self) -> &'static str {
        ID
    }
    fn title(&self) -> &'static str {
        "One type for one role"
    }
    fn description(&self) -> &'static str {
        "Two types or name lists with nearly the same fields, or names that are one name spelled twice (`Injected`, `Injection`)."
    }
    fn reads(&self) -> super::Reads {
        super::Reads::Code(&[super::Need::RECORDS])
    }
    fn per_file(&self) -> bool {
        false
    }
    fn validate(&self, map: &serde_json::Map<String, serde_json::Value>) -> Result<(), String> {
        settings(map).map(|_| ())
    }
    fn settings(&self) -> serde_json::Value {
        serde_json::json!({
            "overlap": {
                "type": "number",
                "exclusiveMinimum": 0,
                "maximum": 1,
                "description": format!("The share of field names two records must have in common (shared over all) to be reported. Default {DEFAULT_OVERLAP}."),
            },
            "minFields": {
                "type": "integer",
                "minimum": 2,
                "description": format!("Fields each record needs before its overlap is judged: small records share fields by chance. Default {DEFAULT_MIN_FIELDS}."),
            },
            "ignore": {
                "type": "array",
                "items": { "type": "string" },
                "description": "Record names never reported, as declared (`Props`).",
            },
            "ceiling": ceiling(),
        })
    }
    fn run(&self, ctx: &Ctx, map: &serde_json::Map<String, serde_json::Value>) -> Vec<Output> {
        // The engine validated the settings; were it not to, the defaults hold.
        let s = settings(map).unwrap_or_default();
        let rules = Rules {
            overlap: s.overlap.unwrap_or(DEFAULT_OVERLAP),
            min_fields: s.min_fields.unwrap_or(DEFAULT_MIN_FIELDS),
            ignore: s.ignore.into_iter().collect(),
        };
        let decls = gather(ctx, &rules);
        let found = report(&decls, &rules);
        let gates = s.ceiling.is_some_and(|c| u64::try_from(found.len()).unwrap_or(u64::MAX) > c);
        found
            .into_iter()
            .map(|mut f| {
                f.advisory = !gates;
                Output::Finding(f)
            })
            .collect()
    }
}

struct Rules {
    overlap: f64,
    min_fields: usize,
    ignore: BTreeSet<String>,
}

/// A record, where it is, and what it is compared by.
struct Decl<'a> {
    file: &'a SourceFile,
    record: Record,
    stem: String,
    /// Field names without case or `_`.
    fields: BTreeSet<String>,
}

fn gather<'a>(ctx: &Ctx<'a>, rules: &Rules) -> Vec<Decl<'a>> {
    let read: Vec<&SourceFile> = ctx.files.iter().filter(|f| !f.is_test && f.pack.caps.records.is_some()).collect();
    let each = ctx.each(&read, |file| {
        let Some((records, tree)) = file.pack.caps.records.zip(file.parsed().tree.as_ref()) else { return Vec::new() };
        (records.records)(tree, &file.text)
    });
    let mut out = Vec::new();
    for (file, records) in read.into_iter().zip(each) {
        let kept = |r: &Record| !rules.ignore.contains(&r.name) && (!r.list || stem::lists_fields(&r.name));
        for record in records.into_iter().filter(kept) {
            let fields = record.fields.iter().map(|f| f.replace('_', "").to_lowercase()).collect();
            let stem = stem::stem(&record.name, record.list);
            out.push(Decl { file, record, stem, fields });
        }
    }
    out.sort_by(|a, b| (&a.file.rel, a.record.row).cmp(&(&b.file.rel, b.record.row)));
    out
}

/// Every record's ancestors by name, transitively: what it is declared on,
/// and what that is declared on, through every record of each name.
fn ancestors(decls: &[Decl]) -> BTreeMap<String, BTreeSet<String>> {
    let mut direct: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for d in decls {
        direct.entry(&d.record.name).or_default().extend(d.record.extends.iter().map(String::as_str));
    }
    let mut out = BTreeMap::new();
    for &name in direct.keys() {
        let mut seen: BTreeSet<String> = BTreeSet::new();
        let mut todo: Vec<&str> = direct.get(name).into_iter().flatten().copied().collect();
        while let Some(up) = todo.pop() {
            if seen.insert(up.to_owned()) {
                todo.extend(direct.get(up).into_iter().flatten().copied());
            }
        }
        out.insert(name.to_owned(), seen);
    }
    out
}

/// The pairs whose fields overlap enough: `(i, j, shared)` with `i < j`.
/// Through an index of who has each field, so a pair that shares nothing
/// is never looked at.
fn overlapping(decls: &[Decl], rules: &Rules) -> Vec<(usize, usize, usize)> {
    let big: Vec<(usize, &Decl)> =
        decls.iter().enumerate().filter(|(_, d)| d.fields.len() >= rules.min_fields).collect();
    let mut by_field: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, f) in big.iter().flat_map(|&(i, d)| d.fields.iter().map(move |f| (i, f.as_str()))) {
        by_field.entry(f).or_default().push(i);
    }
    let mut out = Vec::new();
    for &(i, d) in &big {
        let mut shared: BTreeMap<usize, usize> = BTreeMap::new();
        let later = d.fields.iter().flat_map(|f| by_field.get(f.as_str()).into_iter().flatten()).filter(|&&j| j > i);
        later.for_each(|&j| *shared.entry(j).or_insert(0) += 1);
        let enough = |(j, n): &(usize, usize)| decls.get(*j).is_some_and(|other| share(*n, d, other) >= rules.overlap);
        out.extend(shared.into_iter().filter(enough).map(|(j, n)| (i, j, n)));
    }
    out
}

/// Jaccard: `shared` over the names in either.
fn share(shared: usize, a: &Decl, b: &Decl) -> f64 {
    let all = (a.fields.len() + b.fields.len()).saturating_sub(shared).max(1);
    shared as f64 / all as f64
}

/// The pairs of one stem in different files that share `SPELLING_SHARED`
/// fields. Two of one name in two modules is how many languages scope a
/// name (`Target` in each command that reads one), so those must also
/// overlap by half of `overlap`; and one that every component must give its
/// own (`Props`) is no name to compare by.
fn respelt(decls: &[Decl], rules: &Rules) -> Vec<(usize, usize, usize)> {
    let mut by_stem: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (i, d) in decls.iter().enumerate().filter(|(_, d)| !is_own_props(&d.file.rel, &d.record.name)) {
        by_stem.entry(&d.stem).or_default().push(i);
    }
    let mut out = Vec::new();
    for group in by_stem.values().filter(|g| g.len() > 1) {
        for (n, &i) in group.iter().enumerate() {
            for &j in group.iter().skip(n + 1) {
                let (Some(a), Some(b)) = (decls.get(i), decls.get(j)) else { continue };
                let shared = a.fields.intersection(&b.fields).count();
                let alike = a.record.name != b.record.name || share(shared, a, b) >= rules.overlap / 2.0;
                if a.file.rel != b.file.rel && shared >= SPELLING_SHARED && alike {
                    out.push((i, j, shared));
                }
            }
        }
    }
    out
}

fn report(decls: &[Decl], rules: &Rules) -> Vec<Finding> {
    let up = ancestors(decls);
    let extends = |a: &Decl, b: &Decl| up.get(&a.record.name).is_some_and(|s| s.contains(&b.record.name));
    let apart = |a: &Decl, b: &Decl| {
        let here = a.file.rel == b.file.rel;
        // A list beside the type it lists is that type's fields at run time,
        // where the language cannot read them off the type: one place, not two.
        let beside = here && (a.record.name == b.record.name || a.record.list != b.record.list);
        a.file.pack.id == b.file.pack.id && !beside && !extends(a, b) && !extends(b, a)
    };
    let mut pairs: BTreeMap<(usize, usize), (&'static str, usize)> = BTreeMap::new();
    for (i, j, n) in respelt(decls, rules) {
        pairs.insert((i, j), ("spelling", n));
    }
    // A pair that is both is reported for its fields: the stronger evidence.
    for (i, j, n) in overlapping(decls, rules) {
        pairs.insert((i, j), ("overlap", n));
    }
    // One finding per record, against the first it pairs with: five copies
    // of one shape are four findings to fix, not ten.
    let mut first: BTreeMap<usize, (usize, &str, usize)> = BTreeMap::new();
    let both = |(i, j): (usize, usize)| decls.get(i).zip(decls.get(j));
    for ((i, j), (rule, shared)) in pairs.into_iter().filter(|(p, _)| both(*p).is_some_and(|(a, b)| apart(a, b))) {
        first.entry(j).or_insert((i, rule, shared));
    }
    let found = first.into_iter().filter_map(|(j, (i, rule, n))| both((i, j)).map(|(a, b)| finding(a, b, rule, n)));
    found.collect()
}

fn finding(a: &Decl, b: &Decl, rule: &str, shared: usize) -> Finding {
    let (x, y) = (&a.record.name, &b.record.name);
    let mut names = [x.as_str(), y.as_str()];
    names.sort_unstable();
    let [first, second] = names;
    let key = if x == y { format!("{first} ~ {second} ({})", b.file.rel) } else { format!("{first} ~ {second}") };
    let there = format!("{}:{}", b.file.rel, b.record.row.saturating_add(1));
    let all = a.fields.len() + b.fields.len() - shared;
    let message = if rule == "overlap" {
        format!("`{x}` and `{y}` ({there}) share {shared} of {all} field names — one role, two types: keep one")
    } else {
        format!(
            "`{x}` and `{y}` ({there}) are one name spelled twice, sharing {shared} field name(s) — merge them, or name each for its role"
        )
    };
    let line = u32::try_from(a.record.row).unwrap_or(u32::MAX).saturating_add(1);
    Finding::new(ID, rule, Severity::Low, &a.file.rel, line, &key, &message)
}
