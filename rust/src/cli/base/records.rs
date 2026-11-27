//! What git says of the decision records (#87): a record Proposed since its
//! first commit for more than `proposedDays` (from the run's `Ages`, the one
//! source of a document's age), and a commit since the base
//! that moved `acceptedAtOnce` or more to Accepted at once. Report only, from
//! git's objects as hotspots are: an age is history, and a check reads none.
//! Proposed is legitimate while a decision is under review, which is why it
//! is an age and never a gate.
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::checks::context::{Ages, DocFile};
use crate::checks::decision_records::{ID, git_limits, status_of};
use crate::checks::documents::{Decisions, Status};
use crate::engine::config::CheckSetting;
use crate::engine::run::RunResult;
use crate::git::{self, Dated, GitError};
use crate::lang::markdown;
use crate::report::{Batch, Records, StaleRecord};

/// `None` when the run did not read decision records.
pub(super) fn records(
    root: &Path,
    commit: &str,
    run: &RunResult,
    ages: Option<&Ages>,
) -> Result<Option<Records>, GitError> {
    let (config, docs, ran) = (&run.config, &run.markdown, &run.ran);
    let Some(decisions) = config.documents.decisions.as_ref() else { return Ok(None) };
    let CheckSetting::On { settings, .. } = config.check(ID) else { return Ok(None) };
    let records: Vec<&DocFile> = docs.iter().filter(|d| config.documents.is_decision(&d.rel)).collect();
    if records.is_empty() || !ran.iter().any(|r| r == ID) {
        return Ok(None);
    }
    let (days, at_once) = git_limits(&settings);
    let paths: Vec<&str> = records.iter().map(|r| r.rel.as_str()).collect();
    let proposed = ages.map(|ages| stale(&records, decisions, ages, days)).unwrap_or_default();
    let since = git::dated_touches(root, &format!("{commit}..HEAD"), &paths)?;
    let oids: BTreeSet<&str> = since
        .iter()
        .flat_map(|c| c.files.values())
        .flat_map(|t| [t.before.as_deref(), t.after.as_deref()])
        .flatten()
        .collect();
    let bytes = git::blobs(root, &oids.into_iter().collect::<Vec<_>>())?;
    let accepted_at_once = accepted_together(&since, decisions, &bytes, at_once);
    Ok(Some(Records { proposed, accepted_at_once }))
}

/// The Proposed records first committed more than `days` before the run's
/// commit, oldest first. One not yet committed is new, not stale.
pub(super) fn stale(records: &[&DocFile], decisions: &Decisions, ages: &Ages, days: u64) -> Vec<StaleRecord> {
    let mut out: Vec<StaleRecord> = records
        .iter()
        .filter(|r| status_of(r.doc(), decisions).is_some_and(|(s, _, _)| s == Status::Proposed))
        .filter_map(|r| {
            let age = u64::try_from(ages.days_since(*ages.first.get(&r.rel)?)).unwrap_or(0);
            (age > days).then(|| StaleRecord { file: r.rel.clone(), days: age })
        })
        .collect();
    out.sort_by(|a, b| b.days.cmp(&a.days).then_with(|| a.file.cmp(&b.file)));
    out
}

/// The commits that moved `at_once` or more existing records from another
/// status to Accepted. A record written Accepted was never flipped.
pub(super) fn accepted_together(
    since: &[Dated],
    decisions: &Decisions,
    bytes: &BTreeMap<String, Vec<u8>>,
    at_once: u64,
) -> Vec<Batch> {
    let status = |oid: Option<&String>| {
        let text = std::str::from_utf8(bytes.get(oid?)?).ok()?;
        status_of(&markdown::read(text), decisions).map(|(s, _, _)| s)
    };
    let mut out = Vec::new();
    for commit in since {
        let files: Vec<String> = commit
            .files
            .iter()
            .filter(|(_, t)| t.before.is_some() && status(t.before.as_ref()) != Some(Status::Accepted))
            .filter(|(_, t)| status(t.after.as_ref()) == Some(Status::Accepted))
            .map(|(p, _)| p.clone())
            .collect();
        if files.len() as u64 >= at_once {
            out.push(Batch { commit: commit.id.clone(), files });
        }
    }
    out
}

#[cfg(test)]
mod tests;
