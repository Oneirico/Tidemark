//! How the gate was used in a round (#97): the waivers in force in its tree,
//! and how its committed baseline moved since the round before — entries
//! raised (debt accepted with `--accept-new`) against entries lowered (debt
//! paid). Both are read from the round's own tree, so no CI history is needed;
//! whether `main` ever went red is not in a tree, and is not counted.
use std::collections::BTreeMap;

use serde::Serialize;

use crate::engine::baseline::{Baseline, Entry};
use crate::engine::health::number;
use crate::engine::run::waiver_rates;

use super::RoundRun;

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    /// Findings waived in the round's tree, every rule together.
    pub waived: u32,
    /// `check/rule` → its waivers; only rules with at least one.
    pub waivers_by_rule: BTreeMap<String, WaiverRate>,
    /// The round's `.tidemark/baseline.json`; null with none, or one this
    /// Tidemark cannot read (an older version).
    pub baseline: Option<BaselineUse>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WaiverRate {
    /// Findings of the rule left after waivers.
    pub findings: u32,
    pub waived: u32,
    /// Waived over waived plus left, to three places.
    #[serde(serialize_with = "number")]
    pub waiver_rate: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BaselineUse {
    /// Keys recorded.
    pub entries: usize,
    /// Findings recorded: every entry's count together.
    pub findings: u64,
    pub floors: usize,
    /// Against the round before; null for the first round, or when either
    /// round has no readable baseline.
    pub since_previous: Option<Since>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Since {
    /// Keys new since the round before: debt accepted for something new.
    pub added: usize,
    /// Keys whose count or measure rose: debt accepted.
    pub raised: usize,
    /// Keys whose count or measure fell, none rising: debt paid.
    pub lowered: usize,
    /// Keys gone: debt paid, or its file renamed.
    pub removed: usize,
    /// Floors in both rounds that fell: accepted, as raising the mark is.
    pub floors_lowered: usize,
    /// The added and raised entries, largest rise in count first, then key;
    /// cut to `top`.
    pub accepted: Vec<Accepted>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Accepted {
    pub key: String,
    /// Null for a key new since the round before.
    pub before: Option<Count>,
    pub after: Count,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Count {
    pub n: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub m: Option<u64>,
    /// Each finding's measure, when they differ (#180).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ms: Vec<u64>,
}

impl From<&Entry> for Count {
    fn from(e: &Entry) -> Count {
        Count { n: e.n, m: e.m, ms: e.ms.clone() }
    }
}

fn rose(was: &Entry, now: &Entry) -> bool {
    was.rose_to(now)
}

/// An entry rewritten with its measures listed (#180) has not fallen by that.
fn fell(was: &Entry, now: &Entry) -> bool {
    was.fell_to(now) || now.m < was.m
}

fn since(was: &Baseline, now: &Baseline, top: usize) -> Since {
    let mut out = Since::default();
    for (key, after) in &now.entries {
        let before = was.entries.get(key);
        match before {
            None => out.added += 1,
            Some(b) if rose(b, after) => out.raised += 1,
            Some(b) => {
                out.lowered += usize::from(fell(b, after));
                continue;
            }
        }
        out.accepted.push(Accepted { key: key.clone(), before: before.map(Count::from), after: after.into() });
    }
    out.removed = was.entries.keys().filter(|k| !now.entries.contains_key(*k)).count();
    out.floors_lowered = now.floors.iter().filter(|(k, v)| was.floors.get(*k).is_some_and(|w| *v < w)).count();
    let rise = |a: &Accepted| i64::from(a.after.n) - a.before.as_ref().map_or(0, |b| i64::from(b.n));
    out.accepted.sort_by(|a, b| rise(b).cmp(&rise(a)).then_with(|| a.key.cmp(&b.key)));
    out.accepted.truncate(top);
    out
}

fn baseline_use(now: &Baseline, previous: Option<Option<&Baseline>>, top: usize) -> BaselineUse {
    BaselineUse {
        entries: now.entries.len(),
        findings: now.entries.values().map(|e| u64::from(e.n)).sum(),
        floors: now.floors.len(),
        since_previous: previous.flatten().map(|was| since(was, now, top)),
    }
}

/// `previous` is the round before this one, if there is one.
pub(super) fn usage(r: &RoundRun, previous: Option<&RoundRun>, top: usize) -> Usage {
    let waivers_by_rule = waiver_rates(&r.run.findings, &r.run.waived)
        .into_iter()
        .filter(|(_, rate)| rate.waived > 0)
        .map(|(id, rate)| {
            (id, WaiverRate { findings: rate.findings, waived: rate.waived, waiver_rate: rate.waiver_rate })
        })
        .collect();
    Usage {
        waived: r.run.waived.values().sum(),
        waivers_by_rule,
        baseline: r.baseline.map(|b| baseline_use(b, previous.map(|p| p.baseline), top)),
    }
}

#[cfg(test)]
mod tests;
