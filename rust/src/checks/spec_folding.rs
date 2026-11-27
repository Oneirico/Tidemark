//! `spec-folding` (#90). A spec change that lives in a folder of its own until
//! it is archived, and was folded into the specs but never archived: every
//! one of its deltas already reads, word for word, in the specs. And, when
//! the CLI has read the files' ages from git, a change no commit has touched
//! for `staleDays`.
//!
//! Folding is shingle containment (`docs/research/agent-slop.md` §5): the
//! share of a delta's 8-word runs that some spec holds. A live change's delta
//! is meant to overlap the specs: a block that modifies a requirement restates
//! the whole of it. So a delta is measured a section at a time, every section
//! must be contained, and the result is a candidate, not a failure: findings
//! are report-only. A section that removes a requirement is never in the
//! specs, so a change that removes one is never reported folded: the check
//! errs toward silence.
use std::collections::{BTreeMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};

use super::context::{Ages, Ctx};
use super::documents::Changes;
use super::fields::integer;
use super::finding::{Finding, Severity};
use super::{Check, Output};
use crate::lang::markdown::{self, Kind};

#[cfg(test)]
mod tests;

pub struct SpecFolding;

const ID: &str = "spec-folding";
/// Words to a shingle: the research's, long enough that a shared phrase of a
/// house style is not one.
const WORDS: usize = 8;
const CONTAINMENT: u64 = 90;
const DAY: i64 = 24 * 60 * 60;

impl Check for SpecFolding {
    fn id(&self) -> &'static str {
        ID
    }
    fn title(&self) -> &'static str {
        "Folded spec changes are archived"
    }
    fn description(&self) -> &'static str {
        "Live spec changes whose every delta is already in the specs, and changes untouched for a long time."
    }
    fn per_file(&self) -> bool {
        false
    }
    fn validate(&self, settings: &serde_json::Map<String, serde_json::Value>) -> Result<(), String> {
        for (key, value) in settings {
            match key.as_str() {
                "containment" => {
                    value
                        .as_u64()
                        .filter(|n| (1..=100).contains(n))
                        .ok_or_else(|| "containment: must be an integer from 1 to 100".to_owned())?;
                }
                "staleDays" => {
                    value
                        .as_u64()
                        .filter(|n| *n >= 1)
                        .ok_or_else(|| "staleDays: must be an integer of at least 1".to_owned())?;
                }
                _ => return Err(format!("{key}: unknown setting")),
            }
        }
        Ok(())
    }
    fn settings(&self) -> serde_json::Value {
        let mut containment = integer(
            1,
            "The share, in percent, of each section of each delta the specs must hold for a change to be folded (default 90).",
        );
        if let Some(o) = containment.as_object_mut() {
            o.insert("maximum".to_owned(), serde_json::json!(100));
        }
        serde_json::json!({
            "containment": containment,
            "staleDays": integer(1, "Report a live change no commit has touched for this many days, judged from HEAD's commit time (default: none; needs git)."),
        })
    }
    fn run(&self, ctx: &Ctx, settings: &serde_json::Map<String, serde_json::Value>) -> Vec<Output> {
        let Some(changes) = ctx.documents.changes.as_ref() else { return Vec::new() };
        let live = live_changes(ctx.others, changes);
        if live.is_empty() {
            return Vec::new();
        }
        let containment = settings.get("containment").and_then(serde_json::Value::as_u64).unwrap_or(CONTAINMENT);
        let specs: HashSet<u64> =
            ctx.read_others(&ctx.documents.specs).iter().flat_map(|(_, text)| sections(text)).flatten().collect();
        let mut out = Vec::new();
        for (dir, files) in &live {
            let deltas: Vec<&str> = files.iter().copied().filter(|f| changes.is_delta_in(dir, f)).collect();
            if let Some(f) = folded(ctx, dir, &deltas, &specs, containment) {
                out.push(f);
            }
        }
        let stale = settings.get("staleDays").and_then(serde_json::Value::as_u64);
        if let (Some(days), Some(ages)) = (stale, ctx.ages) {
            out.extend(live.iter().filter_map(|(dir, files)| stale_change(dir, files, ages, days)));
        }
        out.into_iter()
            .map(|mut f| {
                f.advisory = true;
                Output::Finding(f)
            })
            .collect()
    }
}

/// Each live change's folder, with its files, sorted.
fn live_changes<'a>(others: &'a [String], changes: &Changes) -> BTreeMap<String, Vec<&'a str>> {
    let mut live: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    for rel in others {
        if let Some(change) = changes.change_of(rel).filter(|c| !c.archived) {
            live.entry(change.dir).or_default().push(rel);
        }
    }
    live
}

/// A finding when every section of every delta is at least `containment` %
/// in the specs. A change with no delta, or deltas too short to measure, has
/// shown nothing, and is not reported.
fn folded(ctx: &Ctx, dir: &str, deltas: &[&str], specs: &HashSet<u64>, containment: u64) -> Option<Finding> {
    let first = deltas.first()?;
    let mut least: Option<u64> = None;
    for delta in deltas {
        for section in sections(&ctx.read_other(delta)?) {
            let held = section.iter().filter(|s| specs.contains(s)).count() as u64;
            let share = held * 100 / section.len() as u64;
            least = Some(least.map_or(share, |l| l.min(share)));
        }
    }
    let least = least.filter(|l| *l >= containment)?;
    let message = format!(
        "`{dir}` is folded but not archived: every section of its deltas is at least {containment}% in the specs (the least {least}%). Archive it."
    );
    Some(Finding::new(ID, "folded", Severity::Low, first, 0, dir, &message))
}

/// A finding when no file of the change has a commit newer than `days` before
/// HEAD's. A file with no commit is being written, so the change is not stale.
fn stale_change(dir: &str, files: &[&str], ages: &Ages, days: u64) -> Option<Finding> {
    let first = files.first()?;
    let newest = files.iter().map(|f| ages.last.get(*f).copied()).collect::<Option<Vec<i64>>>()?.into_iter().max()?;
    let idle = (ages.now - newest) / DAY;
    (idle >= i64::try_from(days).unwrap_or(i64::MAX)).then(|| {
        let message =
            format!("`{dir}` is live but no commit has touched it for {idle} days. Finish, archive or drop it.");
        Finding::new(ID, "stale", Severity::Low, first, 0, dir, &message)
    })
}

/// A document's shingles, a section at a time: a heading and the prose and
/// code up to the next heading, and what comes before the first. A section
/// shorter than a shingle has none and is left out.
fn sections(text: &str) -> Vec<HashSet<u64>> {
    let mut words: Vec<Vec<String>> = vec![Vec::new()];
    for block in markdown::read(text).blocks {
        if matches!(block.kind, Kind::Heading { .. }) {
            words.push(Vec::new());
        }
        let prose = if matches!(block.kind, Kind::Code { .. }) { &block.text } else { &block.plain };
        if let Some(current) = words.last_mut() {
            current
                .extend(prose.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase));
        }
    }
    words.iter().map(|w| shingles(w)).filter(|s| !s.is_empty()).collect()
}

fn shingles(words: &[String]) -> HashSet<u64> {
    words
        .windows(WORDS)
        .map(|run| {
            let mut h = DefaultHasher::new();
            run.hash(&mut h);
            h.finish()
        })
        .collect()
}
