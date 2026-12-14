//! The health score (#59): one open, explained number per function, 1 to 10,
//! from the measures `complexity` and `size` already take. Report-only — it
//! adds no finding and gates nothing, except the opt-in fall since `--base`
//! (`delta`, #39); the ratchet stays on the findings. The
//! formula is the model `tidemark/health@2`, written down in docs/health.md;
//! changing it bumps the version and goes in the changelog like a key change.
//! @2 added `duplication` (#95): a function another copies, from the
//! `duplication` check's copies, joined to `complexity`'s measures here.
//!
//! Per rule whose measure is over its limit:
//!
//!   points = weight × (1 + log2(measure / limit))
//!
//! so the first step over a limit costs about its weight, and each doubling
//! past it costs the weight again (`duplication` counts from its limit, not
//! past it: a copy at `minShare` is a copy). score = max(1, 10 − Σ points). A function
//! under every limit scores 10; a worse measure never raises the score.
use std::cmp::Ordering;
use std::collections::BTreeMap;

use serde::{Serialize, Serializer};
use serde_json::Value;

use crate::checks::Measures;
use crate::engine::config::{CheckSetting, Config};

pub mod delta;

pub const MODEL: &str = "tidemark/health@2";

/// One rule of the model.
struct Rule {
    name: &'static str,
    measure: fn(&Measures) -> u64,
    check: &'static str,
    setting: &'static str,
    default: u64,
    weight: f64,
    /// A measure at the limit already counts: the limit is the least that
    /// is reported, not the most that is allowed.
    at_limit: bool,
}

// Cyclomatic complexity and nesting weigh most: they are what makes a function
// hard to read; a long parameter list or one dense condition is cheaper to fix.
// A copy weighs as length does: it does not make the function harder to read,
// but a fix that reaches one copy leaves the bug in the other (docs/health.md).
const RULES: [Rule; 7] = [
    Rule {
        name: "cyclomatic",
        measure: |m| m.complexity,
        check: "complexity",
        setting: "maxComplexity",
        default: 15,
        weight: 2.0,
        at_limit: false,
    },
    Rule {
        name: "nesting",
        measure: |m| m.nesting,
        check: "complexity",
        setting: "maxNesting",
        default: 4,
        weight: 2.0,
        at_limit: false,
    },
    Rule {
        name: "bumpy-road",
        measure: |m| m.bumps,
        check: "complexity",
        setting: "maxBumps",
        default: 1,
        weight: 1.5,
        at_limit: false,
    },
    Rule {
        name: "function",
        measure: |m| m.lines,
        check: "size",
        setting: "maxFunctionLines",
        default: 80,
        weight: 1.5,
        at_limit: false,
    },
    Rule {
        name: "parameters",
        measure: |m| m.params,
        check: "complexity",
        setting: "maxParameters",
        default: 5,
        weight: 1.0,
        at_limit: false,
    },
    Rule {
        name: "conditional",
        measure: |m| m.condition_operators,
        check: "complexity",
        setting: "maxConditionOperators",
        default: 2,
        weight: 1.0,
        at_limit: false,
    },
    Rule {
        name: "duplication",
        measure: |m| m.duplicated,
        check: "duplication",
        setting: "minShare",
        default: 80,
        weight: 1.5,
        at_limit: true,
    },
];

/// The limits by rule, in the model's order. A rule whose check is off has none.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Limits(Vec<(&'static str, u64)>);

impl Limits {
    pub fn get(&self, rule: &str) -> Option<u64> {
        self.0.iter().find(|(r, _)| *r == rule).map(|(_, l)| *l)
    }
}

impl Serialize for Limits {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_map(self.0.iter().map(|(k, v)| (k, v)))
    }
}

/// One side of a copy, as the engine collects it from `duplication`.
#[derive(Clone, Debug, PartialEq)]
pub struct Copied {
    pub file: String,
    pub key: String,
    pub line: u32,
    pub share: u64,
}

/// A measured function, as the engine collects it from `complexity`.
#[derive(Clone, Debug, PartialEq)]
pub struct Measured {
    pub file: String,
    pub key: String,
    pub owner: Option<String>,
    pub line: u32,
    pub measures: Measures,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Deduction {
    pub rule: &'static str,
    pub measure: u64,
    pub limit: u64,
    /// Rounded to two places.
    #[serde(serialize_with = "number")]
    pub points: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FunctionHealth {
    pub key: String,
    /// The class, `impl` or receiver it is a method of; absent for a free
    /// function. Not part of the key or the score (#69).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    pub line: u32,
    pub lines: u64,
    /// Rounded to one place.
    #[serde(serialize_with = "number")]
    pub score: f64,
    pub deductions: Vec<Deduction>,
    pub measures: Measures,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FileHealth {
    pub file: String,
    #[serde(serialize_with = "number")]
    pub min: f64,
    /// Line-weighted, rounded to two places.
    #[serde(serialize_with = "number")]
    pub mean: f64,
    pub functions: Vec<FunctionHealth>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Health {
    pub model: &'static str,
    pub limits: Limits,
    #[serde(serialize_with = "number")]
    pub mean: f64,
    pub functions: usize,
    /// Sorted by path.
    pub files: Vec<FileHealth>,
}

/// A whole number is written as an integer (10, not 10.0), as the JavaScript wrote it.
pub(crate) fn number<S: Serializer>(x: &f64, s: S) -> Result<S::Ok, S::Error> {
    let whole = x.fract() == 0.0 && x.abs() < 1e15;
    // Exact: a whole number this small converts without loss.
    if whole { s.serialize_i64(*x as i64) } else { s.serialize_f64(*x) }
}

/// `x` to `places` decimals, as the JavaScript's `Math.round(x * 10 ** p) / 10 ** p`.
pub(crate) fn round(x: f64, places: i32) -> f64 {
    let scale = 10f64.powi(places);
    (x * scale).round() / scale
}

/// The limits this repository sets, by rule. A rule whose check is off
/// (`"size": false`) has no limit and deducts nothing.
pub fn limits_of(config: &Config) -> Limits {
    let mut out = Vec::new();
    for rule in &RULES {
        let CheckSetting::On { settings, .. } = config.check(rule.check) else { continue };
        let limit = settings.get(rule.setting).and_then(Value::as_u64).unwrap_or(rule.default);
        out.push((rule.name, limit));
    }
    Limits(out)
}

/// One function's score and the deductions that explain it.
pub fn score(m: &Measures, limits: &Limits) -> (f64, Vec<Deduction>) {
    let mut deductions = Vec::new();
    let mut lost = 0.0;
    for rule in &RULES {
        let measure = (rule.measure)(m);
        let Some(limit) = limits.get(rule.name).filter(|l| measure > *l || (rule.at_limit && measure == *l)) else {
            continue;
        };
        let points = rule.weight * (1.0 + (measure as f64 / limit as f64).log2());
        lost += points;
        deductions.push(Deduction { rule: rule.name, measure, limit, points: round(points, 2) });
    }
    (round(f64::max(1.0, 10.0 - lost), 1), deductions)
}

// A function's weight in a mean is its code lines: a long unhealthy function
// is more of the file than a short one. An empty body still counts once.
fn weight_of(f: &FunctionHealth) -> f64 {
    f.lines.max(1) as f64
}

fn mean<'a>(fns: impl Iterator<Item = &'a FunctionHealth> + Clone) -> f64 {
    let total: f64 = fns.clone().map(weight_of).sum();
    round(fns.map(|f| f.score * weight_of(f)).sum::<f64>() / total, 2)
}

/// Each copied function's largest share, by file, name and line: the
/// function `complexity` measured at the same place is the one copied.
fn shares(copied: &[Copied]) -> BTreeMap<(&str, &str, u32), u64> {
    let mut out: BTreeMap<(&str, &str, u32), u64> = BTreeMap::new();
    for c in copied {
        let share = out.entry((c.file.as_str(), c.key.as_str(), c.line)).or_default();
        *share = (*share).max(c.share);
    }
    out
}

/// Every function's score, per file and for the repository; `None` when
/// nothing was measured (`complexity` did not run, or found no function).
/// `copied` is empty when `duplication` did not run: it then deducts nothing.
pub fn health_of(measured: Vec<Measured>, copied: &[Copied], config: &Config) -> Option<Health> {
    if measured.is_empty() {
        return None;
    }
    let limits = limits_of(config);
    let shares = shares(copied);
    let mut by_file: BTreeMap<String, Vec<FunctionHealth>> = BTreeMap::new();
    for Measured { file, key, owner, line, mut measures } in measured {
        measures.duplicated = shares.get(&(file.as_str(), key.as_str(), line)).copied().unwrap_or(0);
        let (score, deductions) = score(&measures, &limits);
        let f = FunctionHealth { key, owner, line, lines: measures.lines, score, deductions, measures };
        by_file.entry(file).or_default().push(f);
    }
    let files: Vec<FileHealth> = by_file
        .into_iter()
        .map(|(file, functions)| {
            let min = functions.iter().map(|f| f.score).fold(f64::INFINITY, f64::min);
            FileHealth { file, min, mean: mean(functions.iter()), functions }
        })
        .collect();
    let all = files.iter().flat_map(|f| f.functions.iter());
    Some(Health { model: MODEL, limits, mean: mean(all.clone()), functions: all.count(), files })
}

/// The `n` lowest-scoring functions with their files, worst first: what the text report shows.
pub fn lowest(health: &Health, n: usize) -> Vec<(&str, &FunctionHealth)> {
    let mut all: Vec<(&str, &FunctionHealth)> =
        health.files.iter().flat_map(|f| f.functions.iter().map(|fun| (f.file.as_str(), fun))).collect();
    all.sort_by(|(fa, a), (fb, b)| {
        a.score
            .partial_cmp(&b.score)
            .unwrap_or(Ordering::Equal)
            .then_with(|| fa.cmp(fb))
            .then_with(|| a.key.cmp(&b.key))
    });
    all.truncate(n);
    all
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_duplication;
#[cfg(test)]
mod tests_owner;
