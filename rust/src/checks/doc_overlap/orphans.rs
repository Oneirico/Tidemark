//! Documents nothing links to: no other document's link reaches them, and a
//! reader does not open them first (`roots`), and no tool reads them by path
//! (the specs and live changes `documents` declares), and no generator writes
//! them (a mirror's copy). Report-only. With `orphanDays`
//! and git's ages, only an orphan no commit has touched for that long: one
//! being written is not lost yet. Without the ages, every orphan is shown.
use std::collections::HashSet;

use super::settings::Settings;
use super::{Doc, ID};
use crate::checks::context::Ages;
use crate::checks::finding::{Finding, Severity};
use crate::checks::glob::matches_any;

pub(super) fn orphans(docs: &[Doc], settings: &Settings, ages: Option<&Ages>) -> Vec<Finding> {
    let mut linked: HashSet<String> = HashSet::new();
    for d in docs {
        for link in d.doc.links() {
            if let Some(path) = resolve(d.rel, &link.target).filter(|p| p != d.rel) {
                // A link to a folder reaches its index.
                linked.insert(format!("{path}/index.md"));
                linked.insert(path);
            }
        }
    }
    let copies: Vec<String> = settings.mirrors.iter().map(|m| m.copy.clone()).collect();
    docs.iter()
        .filter(|d| !d.template && !d.reached && !linked.contains(d.rel))
        .filter(|d| !matches_any(d.rel, &settings.roots) && !matches_any(d.rel, &copies))
        .filter(|d| idle(d.rel, settings.orphan_days, ages))
        .map(|d| {
            let message =
                "no other document links here: link it from the index or README it belongs under, or delete it.";
            let mut f = Finding::new(ID, "orphan", Severity::Low, d.rel, 0, "no inbound link", message);
            f.advisory = true;
            f
        })
        .collect()
}

/// Whether `rel` has gone untouched for `days`; true when no age is asked
/// for or none was read. A file git has no commit for is new, not idle.
fn idle(rel: &str, days: Option<u64>, ages: Option<&Ages>) -> bool {
    let (Some(days), Some(ages)) = (days, ages) else { return true };
    ages.last.get(rel).is_some_and(|t| ages.days_since(*t) >= i64::try_from(days).unwrap_or(i64::MAX))
}

/// The repository-relative path a link from `from` reaches; None for a URL,
/// an anchor in the same document, or a path that climbs out of the root.
pub(super) fn resolve(from: &str, target: &str) -> Option<String> {
    let target = target.trim();
    let scheme = target.split_once(':').is_some_and(|(s, _)| !s.is_empty() && !s.contains('/'));
    if scheme || target.starts_with('#') || target.starts_with("//") {
        return None;
    }
    let path = target.split(['#', '?']).next().unwrap_or_default().replace("%20", " ");
    if path.is_empty() {
        return None;
    }
    let mut parts: Vec<&str> = match path.strip_prefix('/') {
        Some(_) => Vec::new(),
        None => from.rsplit_once('/').map(|(dir, _)| dir.split('/').collect()).unwrap_or_default(),
    };
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            _ => parts.push(part),
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}
