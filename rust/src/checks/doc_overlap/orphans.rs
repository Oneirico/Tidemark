//! Documents nothing links to: no other document's link reaches them, and a
//! reader does not open them first (`roots`). Report-only.
use std::collections::HashSet;

use super::settings::Settings;
use super::{Doc, ID};
use crate::checks::finding::{Finding, Severity};
use crate::checks::glob::matches_any;

pub(super) fn orphans(docs: &[Doc], settings: &Settings) -> Vec<Finding> {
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
    docs.iter()
        .filter(|d| !d.template && !matches_any(d.rel, &settings.roots) && !linked.contains(d.rel))
        .map(|d| {
            let message =
                "no other document links here: link it from the index or README it belongs under, or delete it.";
            let mut f = Finding::new(ID, "orphan", Severity::Low, d.rel, 0, "no inbound link", message);
            f.advisory = true;
            f
        })
        .collect()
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
