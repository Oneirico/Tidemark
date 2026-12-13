//! Per-file before and after, first round to last: the files whose code lines
//! moved most, and those whose health did.
use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use super::{RoundRun, maybe};
use crate::engine::health::round;

/// A file as one round has it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileState {
    pub code_lines: u64,
    pub functions: usize,
    pub findings: usize,
    /// The file's line-weighted mean; null with no function measured.
    #[serde(serialize_with = "maybe")]
    pub health: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileMove {
    pub path: String,
    /// Null when the file is not in the first round.
    pub before: Option<FileState>,
    /// Null when the file is not in the last round.
    pub after: Option<FileState>,
    /// After minus before; a missing side counts as 0.
    pub code_lines: i64,
    /// After minus before, two places; null unless both sides have a health.
    #[serde(serialize_with = "maybe")]
    pub health: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Moves {
    /// The first round's name and the last's.
    pub from: String,
    pub to: String,
    /// The `top` files whose code lines moved most, either way.
    pub lines: Vec<FileMove>,
    /// The `top` files whose health moved most, either way.
    pub health: Vec<FileMove>,
}

/// Every file of a round, by path.
pub(super) fn states(r: &RoundRun) -> BTreeMap<String, FileState> {
    let mut out: BTreeMap<String, FileState> = r
        .run
        .sources
        .iter()
        .map(|f| (f.rel.clone(), FileState { code_lines: f.code_lines(), ..FileState::default() }))
        .collect();
    for f in r.run.health.iter().flat_map(|h| &h.files) {
        let state = out.entry(f.file.clone()).or_default();
        state.functions = f.functions.len();
        state.health = Some(f.mean);
    }
    for f in &r.run.findings {
        out.entry(f.file.clone()).or_default().findings += 1;
    }
    out
}

fn moved(path: &str, before: Option<&FileState>, after: Option<&FileState>) -> FileMove {
    let lines = |s: Option<&FileState>| s.map_or(0, |s| i64::try_from(s.code_lines).unwrap_or(i64::MAX));
    let health = match (before.and_then(|s| s.health), after.and_then(|s| s.health)) {
        (Some(b), Some(a)) => Some(round(a - b, 2)),
        _ => None,
    };
    FileMove {
        path: path.to_owned(),
        before: before.copied(),
        after: after.copied(),
        code_lines: lines(after).saturating_sub(lines(before)),
        health,
    }
}

/// The `top` moves by `size`, largest first, ties by path; none that did not move.
fn largest(all: &[FileMove], top: usize, size: impl Fn(&FileMove) -> f64) -> Vec<FileMove> {
    let mut out: Vec<FileMove> = all.iter().filter(|m| size(m) > 0.0).cloned().collect();
    out.sort_by(|a, b| size(b).total_cmp(&size(a)).then_with(|| a.path.cmp(&b.path)));
    out.truncate(top);
    out
}

pub(super) fn moves(first: &RoundRun, last: &RoundRun, top: usize) -> Moves {
    let (before, after) = (states(first), states(last));
    // Files with no state are findings with no file (a repository-wide one).
    let paths: BTreeSet<&String> = before.keys().chain(after.keys()).filter(|p| !p.is_empty()).collect();
    let all: Vec<FileMove> = paths.into_iter().map(|p| moved(p, before.get(p), after.get(p))).collect();
    Moves {
        from: first.name.to_owned(),
        to: last.name.to_owned(),
        lines: largest(&all, top, |m| m.code_lines.unsigned_abs() as f64),
        health: largest(&all, top, |m| m.health.map_or(0.0, f64::abs)),
    }
}
