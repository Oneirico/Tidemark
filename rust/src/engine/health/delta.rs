//! The health delta (#39): with `--base`, a file the change touches whose
//! health fell by more than `complexity.maxHealthFall` since that commit is a
//! finding. Off unless the setting is there; the score's formula is unchanged.
//!
//! A file's health here is its line-weighted `mean` (docs/health.md), not its
//! `min`: one new short helper over a limit should not read as the whole file
//! falling, and a long function that got worse moves the mean the most.
//! Only a file in both trees can fall: a new file has no health to fall from,
//! and an untouched one scores the same in both, since both are judged by
//! today's config.
use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use super::{FileHealth, Health};
use crate::checks::complexity::HEALTH_FALL as SETTING;
use crate::checks::finding::{BaselineState, Finding, Severity};
use crate::engine::config::{CheckSetting, Config};

const CHECK: &str = "complexity";
pub const RULE: &str = "health-fell";

/// The fall the repository allows, when it gates on one.
pub fn max_fall(config: &Config) -> Option<f64> {
    let CheckSetting::On { settings, .. } = config.check(CHECK) else { return None };
    settings.get(SETTING).and_then(Value::as_f64)
}

/// The touched files whose health fell by more than `max` from `was` to `now`.
/// Each is above the mark — the mark here is the old tree, never the baseline
/// file, so there is nothing to record and nothing `--accept-new` could take.
pub fn fallen(now: &Health, was: &Health, touched: &BTreeSet<String>, max: f64, since: &str) -> Vec<Finding> {
    let before: BTreeMap<&str, &FileHealth> = was.files.iter().map(|f| (f.file.as_str(), f)).collect();
    let mut out = Vec::new();
    for file in now.files.iter().filter(|f| touched.contains(&f.file)) {
        let Some(old) = before.get(file.file.as_str()) else { continue };
        let fall = old.mean - file.mean;
        // Means carry two places; a fall at exactly the setting is within it.
        if fall - max <= 1e-9 {
            continue;
        }
        let message = format!(
            "health fell from {} to {} since {since} (more than {CHECK}.{SETTING} {max}){} — \
             see `tidemark report --format json` for each function's deductions",
            old.mean,
            file.mean,
            worst(file).unwrap_or_default()
        );
        let mut f = Finding::new(CHECK, RULE, Severity::Medium, &file.file, 0, "health", &message);
        f.baseline = Some(BaselineState::New);
        out.push(f);
    }
    out
}

/// The function that costs the file most, named so the reader knows where to start.
fn worst(file: &FileHealth) -> Option<String> {
    let f = file.functions.iter().filter(|f| f.score < 10.0).min_by(|a, b| a.score.total_cmp(&b.score))?;
    Some(format!("; lowest {}() at {}", f.key, f.score))
}

#[cfg(test)]
mod tests;
