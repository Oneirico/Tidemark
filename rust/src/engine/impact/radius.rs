//! What depends on a change (#203, ADR-0006 §2.7): for each changed file, the
//! files the walk of §2.3 passes that are not test code, and a tier read from
//! how many import it directly. A count a person can check, never a score.
use std::collections::{BTreeSet, VecDeque};

use super::graph::Edges;
use super::{Changed, Kind, Status};
use crate::engine::config::Tiers;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tier {
    None,
    Low,
    Medium,
    High,
}

impl Tier {
    pub fn as_str(self) -> &'static str {
        match self {
            Tier::None => "none",
            Tier::Low => "low",
            Tier::Medium => "medium",
            Tier::High => "high",
        }
    }

    /// The tier of a file `direct` files import.
    fn of(direct: usize, tiers: &Tiers) -> Tier {
        match direct {
            n if n >= tiers.high => Tier::High,
            n if n >= tiers.medium => Tier::Medium,
            n if n >= tiers.low => Tier::Low,
            _ => Tier::None,
        }
    }
}

/// One changed file and the code that depends on it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dependents {
    pub file: String,
    pub tier: Tier,
    /// The files that import it, sorted: what the tier is read from.
    pub direct: Vec<String>,
    /// How many files depend on it at any depth, the direct ones included.
    pub transitive: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Radius {
    /// The highest tier of `files`.
    pub tier: Tier,
    /// How many files depend on any changed file, those files left out.
    pub dependents: usize,
    pub thresholds: Tiers,
    pub files: Vec<Dependents>,
}

/// What the walk reads of the tree.
pub(super) struct Graph<'a> {
    pub importers: &'a Edges,
    /// As for the tests: of a file the graph cannot place, the map does not
    /// say that nothing depends on it.
    pub mapped: &'a dyn Fn(&str) -> bool,
    /// A test file, where the walk ends.
    pub stops: &'a dyn Fn(&str) -> bool,
    /// A file that is not test code.
    pub counts: &'a dyn Fn(&str) -> bool,
}

/// The radius of `changed`. A deleted file is in no graph, and nothing
/// depends on a test.
pub(super) fn radius(graph: &Graph, changed: &[Changed], tiers: &Tiers) -> Radius {
    let Graph { importers, mapped, stops, counts } = *graph;
    let here: BTreeSet<&str> =
        changed.iter().filter(|c| c.status != Status::Deleted).map(|c| c.file.as_str()).collect();
    let mut files = Vec::new();
    let mut all: BTreeSet<&str> = BTreeSet::new();
    for c in changed.iter().filter(|c| c.status != Status::Deleted && c.kind != Kind::Test) {
        let code = matches!(c.kind, Kind::Source | Kind::Support);
        if (code && !mapped(&c.file)) || stops(&c.file) {
            continue;
        }
        let direct: Vec<String> =
            importers.get(&c.file).into_iter().flatten().filter(|f| *f != &c.file && counts(f)).cloned().collect();
        if !code && direct.is_empty() {
            continue;
        }
        let reached: Vec<&str> = passed(importers, &c.file, stops).into_iter().filter(|f| counts(f)).collect();
        files.push(Dependents {
            file: c.file.clone(),
            tier: Tier::of(direct.len(), tiers),
            direct,
            transitive: reached.len(),
        });
        all.extend(reached.into_iter().filter(|f| !here.contains(f)));
    }
    let tier = files.iter().map(|f| f.tier).max().unwrap_or(Tier::None);
    Radius { tier, dependents: all.len(), thresholds: tiers.clone(), files }
}

/// Every file the walk from `start` passes, `start` left out: its importers
/// to any depth, never past a test. The seen set ends it on a cycle.
fn passed<'e>(importers: &'e Edges, start: &'e str, stops: &dyn Fn(&str) -> bool) -> BTreeSet<&'e str> {
    let mut seen: BTreeSet<&str> = BTreeSet::from([start]);
    let mut queue: VecDeque<&str> = VecDeque::from([start]);
    while let Some(at) = queue.pop_front() {
        for next in importers.get(at).into_iter().flatten() {
            if !stops(next) && seen.insert(next) {
                queue.push_back(next);
            }
        }
    }
    seen.remove(start);
    seen
}
