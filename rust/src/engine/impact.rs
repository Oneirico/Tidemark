//! The change map (#54, ADR-0006): from the files one change touched, the
//! test files that reach them through imports, the changed source no test
//! reaches, where the graph is blind, and the per-repository rules that
//! matched, and the code that depends on the change (#203). A pure function of the files it is given; report only.
use std::collections::{BTreeMap, BTreeSet};

use crate::checks::context::SourceFile;
use crate::checks::glob::matches_any;
use crate::engine::config::ImpactSettings;
use crate::lang::pack_of;

mod graph;
pub mod links;
mod radius;
mod walk;

pub use radius::{Dependents, Radius, Tier};

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_aliases;
#[cfg(test)]
mod tests_blind;
#[cfg(test)]
mod tests_languages;
#[cfg(test)]
mod tests_radius;

/// The model the map is written in: `schema/impact.schema.json`.
pub const SCHEMA: &str = "tidemark/impact@1";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    Added,
    Modified,
    Deleted,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Added => "added",
            Status::Modified => "modified",
            Status::Deleted => "deleted",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// `impact.tests` matches it: where a walk stops.
    Test,
    /// Test code that is not a test (the run's `tests` match it): a helper.
    Support,
    Source,
    /// No pack reads it (or it is too large, or not UTF-8, to read).
    Other,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Test => "test",
            Kind::Support => "support",
            Kind::Source => "source",
            Kind::Other => "other",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Changed {
    pub file: String,
    pub language: Option<&'static str>,
    pub status: Status,
    pub kind: Kind,
}

/// The shortest import path from a test to one changed file, test first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reach {
    pub changed: String,
    pub path: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Affected {
    pub file: String,
    pub language: Option<&'static str>,
    pub reaches: Vec<Reach>,
    /// The rules that name it.
    pub rules: Vec<String>,
}

/// An import that should land in the repository and does not: 1-based line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unresolved {
    pub file: String,
    pub line: usize,
    pub target: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuleMatch {
    pub name: String,
    pub matched: Vec<String>,
    pub tests: Vec<String>,
    pub suites: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Impact {
    pub changed: Vec<Changed>,
    pub tests: Vec<Affected>,
    pub unreached: Vec<String>,
    /// Changed source and support files of a language whose imports the map
    /// does not follow, or that an import it could not follow may name: no
    /// test can be said to reach them, or not to.
    pub unmapped: Vec<String>,
    pub unresolved: Vec<Unresolved>,
    pub rules: Vec<RuleMatch>,
    /// The code that depends on the change (#203).
    pub radius: Radius,
}

/// What the map is drawn from.
pub struct Input<'a> {
    /// The source files of the tree, as the run collects them.
    pub files: &'a [SourceFile],
    /// Every file in the tree, excluded or not: what a rule's `tests` match.
    pub tree: &'a [String],
    /// Every manifest a pack reads (`package.json`, `pyproject.toml`): path, text.
    pub manifests: &'a [(String, String)],
    /// The files that differ from the base.
    pub changed: &'a BTreeMap<String, Status>,
    /// The run's `tests` globs: what a deleted file's kind is read from, as
    /// the collected files' `is_test` is for the rest.
    pub support: &'a [String],
    pub settings: &'a ImpactSettings,
    pub workers: usize,
}

pub fn map(input: &Input) -> Impact {
    let settings = input.settings;
    let is_test = |rel: &str| matches_any(rel, &settings.tests);
    let changed = classify(input, &is_test);
    let index = graph::Index::new(input.files, input.tree, input.manifests, &settings.roots);
    let (edges, unresolved) = graph::graph(&index, input.files, input.workers);
    let mapped = graph::mapped(input.files, &unresolved);
    let importers = walk::reversed(&edges);
    let walked = walk_changes(&importers, &changed, &|rel| mapped.contains(rel), &is_test);
    let test_code: BTreeSet<&str> = input.files.iter().filter(|f| f.is_test).map(|f| f.rel.as_str()).collect();
    let counts = |rel: &str| !is_test(rel) && !test_code.contains(rel);
    let graph =
        radius::Graph { importers: &importers, mapped: &|rel| mapped.contains(rel), stops: &is_test, counts: &counts };
    let radius = radius::radius(&graph, &changed, &settings.tiers);
    let Walked { mut tests, unreached, unmapped } = walked;
    let rules = rule_matches(input, &changed);
    for rule in &rules {
        for test in &rule.tests {
            affected(&mut tests, test).rules.push(rule.name.clone());
        }
    }
    let mut tests: Vec<Affected> = tests.into_values().collect();
    for t in &mut tests {
        t.rules.sort();
        t.rules.dedup();
    }
    Impact { changed, tests, unreached, unmapped, unresolved, rules, radius }
}

/// Each changed file with its language and kind. A deleted file's kind is
/// read from its path, as it would have been while it was there.
fn classify(input: &Input, is_test: &dyn Fn(&str) -> bool) -> Vec<Changed> {
    let by_rel: BTreeMap<&str, &SourceFile> = input.files.iter().map(|f| (f.rel.as_str(), f)).collect();
    let kind = |rel: &str, status: Status| {
        let (read, support) = match by_rel.get(rel) {
            _ if status == Status::Deleted => (pack_of(rel).is_some(), matches_any(rel, input.support)),
            None => (false, false),
            Some(f) => (true, f.is_test),
        };
        match (read, support) {
            (false, _) => Kind::Other,
            _ if is_test(rel) => Kind::Test,
            (true, true) => Kind::Support,
            (true, false) => Kind::Source,
        }
    };
    input
        .changed
        .iter()
        .map(|(rel, status)| Changed {
            file: rel.clone(),
            language: pack_of(rel).map(|p| p.id),
            status: *status,
            kind: kind(rel, *status),
        })
        .collect()
}

struct Walked {
    tests: BTreeMap<String, Affected>,
    unreached: Vec<String>,
    unmapped: Vec<String>,
}

/// The tests each changed file reaches, by test; the changed source none
/// reaches; and the changed code the graph cannot follow. A file no pack
/// reads is walked too: a test may import it (`./data.json`). A deleted one
/// is not: no test can run it or import it now.
fn walk_changes(
    importers: &graph::Edges,
    changed: &[Changed],
    mapped: &dyn Fn(&str) -> bool,
    is_test: &dyn Fn(&str) -> bool,
) -> Walked {
    let mut out = Walked { tests: BTreeMap::new(), unreached: Vec::new(), unmapped: Vec::new() };
    for c in changed.iter().filter(|c| c.status != Status::Deleted) {
        let code = matches!(c.kind, Kind::Source | Kind::Support);
        if code && !mapped(&c.file) {
            out.unmapped.push(c.file.clone());
            continue;
        }
        if c.kind == Kind::Other && is_test(&c.file) {
            continue;
        }
        let found = walk::tests_reaching(importers, &c.file, is_test);
        if found.is_empty() && c.kind == Kind::Source {
            out.unreached.push(c.file.clone());
        }
        for (test, path) in found {
            affected(&mut out.tests, &test).reaches.push(Reach { changed: c.file.clone(), path });
        }
    }
    out
}

/// The entry for `test`, made on first use. Changed files are visited in
/// path order, so its reaches are too.
fn affected<'m>(tests: &'m mut BTreeMap<String, Affected>, test: &str) -> &'m mut Affected {
    tests.entry(test.to_owned()).or_insert_with(|| Affected {
        file: test.to_owned(),
        language: pack_of(test).map(|p| p.id),
        reaches: Vec::new(),
        rules: Vec::new(),
    })
}

/// The rules a changed file matches, in the config's order.
fn rule_matches(input: &Input, changed: &[Changed]) -> Vec<RuleMatch> {
    let mut out = Vec::new();
    for rule in &input.settings.rules {
        let matched: Vec<String> =
            changed.iter().filter(|c| matches_any(&c.file, &rule.when)).map(|c| c.file.clone()).collect();
        if matched.is_empty() {
            continue;
        }
        let tests: Vec<String> = input.tree.iter().filter(|p| matches_any(p, &rule.tests)).cloned().collect();
        out.push(RuleMatch { name: rule.name.clone(), matched, tests, suites: rule.suites.clone() });
    }
    out
}
