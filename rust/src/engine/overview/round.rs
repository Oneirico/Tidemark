//! One round's numbers: totals, findings, bands and the ranked functions.
use std::cmp::Reverse;

use super::classes::{self, ClassRow};
use super::{Band, COMPLEXITY_BANDS, Findings, FunctionRow, PARAMETER_BANDS, Round, RoundRun, Totals};
use crate::checks::finding::Finding;
use crate::engine::health::Health;

/// Every measured function of a run, with its file.
fn rows(health: Option<&Health>) -> Vec<FunctionRow> {
    let Some(health) = health else { return Vec::new() };
    health
        .files
        .iter()
        .flat_map(|f| {
            f.functions.iter().map(|fun| FunctionRow {
                file: f.file.clone(),
                key: fun.key.clone(),
                owner: fun.owner.clone(),
                line: fun.line,
                complexity: fun.measures.complexity,
                params: fun.measures.params,
                lines: fun.lines,
                score: fun.score,
            })
        })
        .collect()
}

/// The top-level directory a path lies in; `.` for a file at the root.
pub(super) fn directory_of(path: &str) -> &str {
    path.split_once('/').map_or(".", |(dir, _)| dir)
}

fn findings(all: &[Finding]) -> Findings {
    let mut out = Findings { total: all.len(), ..Findings::default() };
    for f in all {
        *out.by_rule.entry(format!("{}/{}", f.check, f.rule)).or_default() += 1;
        *out.by_directory.entry(directory_of(&f.file).to_owned()).or_default() += 1;
    }
    out
}

pub(super) fn bands(bounds: &[(u64, Option<u64>)], values: impl Iterator<Item = u64> + Clone) -> Vec<Band> {
    bounds
        .iter()
        .map(|&(from, to)| Band {
            from,
            to,
            functions: values.clone().filter(|v| *v >= from && to.is_none_or(|t| *v <= t)).count(),
        })
        .collect()
}

/// The first `top` rows by `rank`, ties by file then key, so the order is stable.
fn ranked<K: Ord>(rows: &[FunctionRow], top: usize, rank: impl Fn(&FunctionRow) -> K) -> Vec<FunctionRow> {
    let mut out = rows.to_vec();
    out.sort_by(|a, b| rank(a).cmp(&rank(b)).then_with(|| a.file.cmp(&b.file)).then_with(|| a.key.cmp(&b.key)));
    out.truncate(top);
    out
}

pub(super) fn measure(r: &RoundRun, previous: Option<&RoundRun>, classes: &[ClassRow], top: usize) -> Round {
    let sources = &r.run.sources;
    let tests: Vec<_> = sources.iter().filter(|f| f.is_test).collect();
    let rows = rows(r.run.health.as_ref());
    let totals = Totals {
        files: sources.len(),
        test_files: tests.len(),
        code_lines: sources.iter().map(|f| f.code_lines()).sum(),
        test_code_lines: tests.iter().map(|f| f.code_lines()).sum(),
        functions: rows.len(),
        methods: rows.iter().filter(|f| f.owner.is_some()).count(),
        classes: classes::counts(classes),
        health: r.run.health.as_ref().map(|h| h.mean),
    };
    Round {
        name: r.name.to_owned(),
        reference: r.reference.to_owned(),
        commit: r.commit.to_owned(),
        totals,
        findings: findings(&r.run.findings),
        complexity: bands(&COMPLEXITY_BANDS, rows.iter().map(|f| f.complexity)),
        parameters: bands(&PARAMETER_BANDS, rows.iter().map(|f| f.params)),
        most_complex: ranked(&rows, top, |f| (Reverse(f.complexity), Reverse(f.lines))),
        widest: ranked(&rows, top, |f| (Reverse(f.params), Reverse(f.complexity))),
        largest_classes: classes::largest(classes, top),
        gate: super::usage::usage(r, previous, top),
    }
}
