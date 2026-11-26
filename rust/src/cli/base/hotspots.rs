//! The files a feature keeps changing (#53): changed in most commits since
//! the base, with their size and complexity findings. Report only: a hotspot
//! never gates.
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use crate::checks::context::SourceFile;
use crate::checks::finding::Finding;
use crate::git::{self, GitError};
use crate::report::{HotFinding, Hotspot};

const HOTSPOT_CHECKS: &[&str] = &["size", "complexity"];
const TOP: usize = 10;

pub(super) fn hotspots(
    root: &Path,
    commit: &str,
    sources: &[SourceFile],
    findings: &[Finding],
) -> Result<Vec<Hotspot>, GitError> {
    Ok(rank(&git::commits_per_file(root, commit)?, sources, findings))
}

/// The `TOP` files the run read, most commits first, then by path.
pub(super) fn rank(counts: &BTreeMap<String, u32>, sources: &[SourceFile], findings: &[Finding]) -> Vec<Hotspot> {
    let by_rel: HashMap<&str, &SourceFile> = sources.iter().map(|f| (f.rel.as_str(), f)).collect();
    let mut hot: Vec<(&String, u32, &SourceFile)> =
        counts.iter().filter_map(|(rel, n)| by_rel.get(rel.as_str()).map(|f| (rel, *n, *f))).collect();
    hot.sort_by(|(a, x, _), (b, y, _)| y.cmp(x).then_with(|| a.cmp(b)));
    hot.into_iter()
        .take(TOP)
        .map(|(rel, commits, file)| Hotspot {
            file: rel.clone(),
            commits,
            lines: file.code().iter().filter(|l| !l.trim().is_empty()).count(),
            test: file.is_test,
            findings: findings
                .iter()
                .filter(|f| f.file == *rel && HOTSPOT_CHECKS.contains(&f.check.as_str()))
                .map(|f| HotFinding {
                    check: f.check.clone(),
                    rule: f.rule.clone(),
                    key: f.key.clone(),
                    measure: f.measure,
                    message: f.message.clone(),
                })
                .collect(),
        })
        .collect()
}
