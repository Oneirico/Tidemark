//! The overview (#73): rounds of a repository side by side, each tree run in
//! memory by today's config, as `tidemark/overview@1` (docs/overview.md).
//! Report-only, and a plain serialisable value: the text summary and a page
//! (#74) both draw it whole, and neither recomputes a number.
//!
//! Bands are fixed here, not read from the config, so rounds and
//! repositories compare; changing one, or a field's meaning, bumps the format.
use serde::{Serialize, Serializer};

use crate::engine::baseline::Baseline;
use crate::engine::health::{MODEL, number};
use crate::engine::run::RunResult;

mod classes;
mod moves;
mod round;
mod usage;

pub use classes::{ClassCounts, ClassRow};
pub use moves::{FileMove, FileState, Moves};
pub use usage::{Accepted, BaselineUse, Count, Since, Usage, WaiverRate};

pub const FORMAT: &str = "tidemark/overview@1";

/// Cyclomatic complexity: 1–5, 6–10, 11–15, 16–25, over 25.
pub const COMPLEXITY_BANDS: [(u64, Option<u64>); 5] =
    [(1, Some(5)), (6, Some(10)), (11, Some(15)), (16, Some(25)), (26, None)];
/// Parameters: 0–2, 3–5, 6–8, 9 and over.
pub const PARAMETER_BANDS: [(u64, Option<u64>); 4] = [(0, Some(2)), (3, Some(5)), (6, Some(8)), (9, None)];

/// One round to measure: a name the user gave, the ref as given, the commit
/// it resolved to, today's config's run over that commit's tree, and the
/// baseline that tree commits (None with none, or one this Tidemark cannot read).
pub struct RoundRun<'a> {
    pub name: &'a str,
    pub reference: &'a str,
    pub commit: &'a str,
    pub run: &'a RunResult,
    pub baseline: Option<&'a Baseline>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    pub format: &'static str,
    pub tidemark: String,
    /// The health model every round's `health` is scored by. One binary
    /// scores every round, so rounds within an overview always compare; two
    /// overviews compare only when theirs match (#95).
    pub health_model: &'static str,
    /// `--top`: how many rows each ranked list holds at most.
    pub top: usize,
    /// In the order given; the first is "before", the last "after".
    pub rounds: Vec<Round>,
    pub files: Moves,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Round {
    pub name: String,
    #[serde(rename = "ref")]
    pub reference: String,
    pub commit: String,
    pub totals: Totals,
    pub findings: Findings,
    pub complexity: Vec<Band>,
    pub parameters: Vec<Band>,
    pub most_complex: Vec<FunctionRow>,
    pub widest: Vec<FunctionRow>,
    pub largest_classes: Vec<ClassRow>,
    /// How the gate was used (#97): waivers, and the baseline's moves.
    pub gate: Usage,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Totals {
    pub files: usize,
    pub test_files: usize,
    pub code_lines: u64,
    pub test_code_lines: u64,
    pub functions: usize,
    /// Functions with an owner (#69).
    pub methods: usize,
    pub classes: ClassCounts,
    /// The health model's line-weighted mean; null with no function measured.
    #[serde(serialize_with = "maybe")]
    pub health: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Findings {
    pub total: usize,
    /// `check/rule`, as SARIF's `ruleId`.
    pub by_rule: std::collections::BTreeMap<String, usize>,
    /// The path's first segment; `.` for a file at the root.
    pub by_directory: std::collections::BTreeMap<String, usize>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Band {
    pub from: u64,
    /// Inclusive; null for the open top band.
    pub to: Option<u64>,
    pub functions: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FunctionRow {
    pub file: String,
    pub key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    pub line: u32,
    pub complexity: u64,
    pub params: u64,
    pub lines: u64,
    #[serde(serialize_with = "number")]
    pub score: f64,
}

/// A number written as the health report writes it, or null.
pub(crate) fn maybe<S: Serializer>(x: &Option<f64>, s: S) -> Result<S::Ok, S::Error> {
    match x {
        Some(v) => number(v, s),
        None => s.serialize_none(),
    }
}

/// The overview of `rounds`, at least two of them (the CLI refuses fewer).
pub fn overview(rounds: &[RoundRun], version: &str, top: usize) -> Overview {
    let measured: Vec<Round> = rounds
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let previous = i.checked_sub(1).and_then(|p| rounds.get(p));
            round::measure(r, previous, &classes::classes_of(&r.run.sources), top)
        })
        .collect();
    let files = match (rounds.first(), rounds.last()) {
        (Some(first), Some(last)) => moves::moves(first, last, top),
        _ => Moves::default(),
    };
    Overview { format: FORMAT, tidemark: version.to_owned(), health_model: MODEL, top, rounds: measured, files }
}

#[cfg(test)]
mod tests;
