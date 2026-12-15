//! `complexity` (#49): how tangled a function is, where `size` says only how
//! long. Agents break hard-to-read code about twice as often as healthy code,
//! and fix most of what they are shown, so each message says what to do.
//! Five rules, per function, in every language whose pack has `health`:
//!
//!   cyclomatic   1 + decision points over `maxComplexity` (15, Lizard's CCN);
//!   nesting      control blocks nested over `maxNesting` (4, ESLint max-depth);
//!   bumpy-road   more than `maxBumps` (1) of the outermost control blocks nest
//!                `bumpDepth` (2) deep: each a function waiting to be extracted;
//!   parameters   over `maxParameters` (5; ESLint's 3 fails most code wholesale);
//!   conditional  one `if`/`while` condition with over `maxConditionOperators`
//!                (2) boolean operators.
//!
//! Every rule is measured and keyed by the function's name, so a function
//! already over a limit fails again when it gets worse.
//!
//! Every function's measures, over a limit or not, also go out as a
//! `Measured` record — not a finding — for the health score (#59).
use serde_json::{Map, Value};

use super::context::{Ctx, SourceFile};
use super::fields::integer;
use super::finding::{Finding, Severity};
use super::size::{Setting, limit, validate_settings};
use super::{Check, Measures, Output};

mod measure;

use measure::{Tally, measures};

pub struct Complexity;

const COMPLEXITY: (&str, u64) = ("maxComplexity", 15);
const NESTING: (&str, u64) = ("maxNesting", 4);
const BUMPS: (&str, u64) = ("maxBumps", 1);
const BUMP_DEPTH: (&str, u64) = ("bumpDepth", 2);
const PARAMETERS: (&str, u64) = ("maxParameters", 5);
const OPERATORS: (&str, u64) = ("maxConditionOperators", 2);
/// Measure test files too: for a repository that is mostly tests.
const TESTS: &str = "tests";
/// Read by the engine, not here: a fall needs the old tree (`--base`, #39).
pub const HEALTH_FALL: &str = "maxHealthFall";

struct Limits {
    complexity: u64,
    nesting: u64,
    bumps: u64,
    bump_depth: u64,
    parameters: u64,
    operators: u64,
}

impl Check for Complexity {
    fn id(&self) -> &'static str {
        "complexity"
    }
    fn title(&self) -> &'static str {
        "Functions stay simple enough to change safely"
    }
    fn description(&self) -> &'static str {
        "Per function, in every language Tidemark reads: cyclomatic complexity, nesting depth, bumpy roads (several nested chunks), too many parameters, and conditions with many boolean operators. A function over a limit fails again when it gets worse."
    }
    fn reads(&self) -> super::Reads {
        super::Reads::Code(&[super::Need::FUNCTIONS, super::Need::HEALTH])
    }
    fn per_file(&self) -> bool {
        true
    }
    fn by_chunk(&self) -> bool {
        true
    }
    fn validate(&self, settings: &Map<String, Value>) -> Result<(), String> {
        let limits = [COMPLEXITY, NESTING, BUMPS, BUMP_DEPTH, PARAMETERS, OPERATORS];
        let mut known: Vec<(&str, Setting)> = limits.iter().map(|(name, _)| (*name, Setting::Limit)).collect();
        known.push((TESTS, Setting::Flag));
        known.push((HEALTH_FALL, Setting::Points));
        validate_settings(settings, &known)
    }
    fn settings(&self) -> serde_json::Value {
        let limit = |(name, default): (&str, u64), what: &str| {
            (name.to_owned(), integer(1, &format!("{what} (default {default}).")))
        };
        let mut out: Map<String, Value> = [
            limit(COMPLEXITY, "Cyclomatic complexity a function may have: 1 + its decision points"),
            limit(NESTING, "Control blocks a function may nest"),
            limit(BUMPS, "Separately nested chunks a function may have"),
            limit(BUMP_DEPTH, "How deep a chunk must nest to count as a bump"),
            limit(PARAMETERS, "Parameters a function may take (self and cls are not counted)"),
            limit(OPERATORS, "Boolean operators one if/while condition may have"),
        ]
        .into_iter()
        .collect();
        let tests = "Measure test files too (default false): for a repository that is mostly tests.";
        out.insert(TESTS.to_owned(), serde_json::json!({ "type": "boolean", "description": tests }));
        let fall = "With --base: the most a file the change touches may lose of its health (the line-weighted mean, docs/health.md) since that commit; a larger fall is a finding. Off unless set.";
        out.insert(
            HEALTH_FALL.to_owned(),
            serde_json::json!({ "type": "number", "exclusiveMinimum": 0, "maximum": 9, "description": fall }),
        );
        Value::Object(out)
    }
    fn run(&self, ctx: &Ctx, settings: &Map<String, Value>) -> Vec<Output> {
        let limits = Limits {
            complexity: limit(settings, COMPLEXITY),
            nesting: limit(settings, NESTING),
            bumps: limit(settings, BUMPS),
            bump_depth: limit(settings, BUMP_DEPTH),
            parameters: limit(settings, PARAMETERS),
            operators: limit(settings, OPERATORS),
        };
        let tests = settings.get(TESTS).and_then(Value::as_bool).unwrap_or(false);
        let mut out = Vec::new();
        for file in ctx.files.iter().filter(|f| tests || !f.is_test) {
            let (Some(functions), Some(health)) = (file.pack.caps.functions, file.pack.caps.health) else { continue };
            for m in measures(file, functions, health) {
                out.extend(findings(file, &m, &limits).into_iter().map(Output::Finding));
                out.push(measured(file, &m, limits.bump_depth));
            }
        }
        out
    }
}

fn findings(file: &SourceFile, m: &Tally, limits: &Limits) -> Vec<Finding> {
    let mut out = Vec::new();
    let mut at = |rule: &str, severity, measure: u64, message: String, line: u32| {
        let mut f = Finding::new("complexity", rule, severity, &file.rel, line, &m.name, &message);
        f.measure = Some(measure);
        out.push(f);
    };
    let name = format!("{}()", m.name);
    let (max, n) = (limits.complexity, m.complexity);
    if n > max {
        let message = format!(
            "{name} has cyclomatic complexity {n} (limit {max}) — extract branches into named functions, or turn a chain of cases into a table"
        );
        at("cyclomatic", Severity::Medium, n, message, m.line);
    }
    let (max, n) = (limits.nesting, m.nesting);
    if n > max {
        let message = format!(
            "{name} nests control blocks {n} deep (limit {max}) — return early, or extract the inner block into a function"
        );
        at("nesting", Severity::Medium, n, message, m.line);
    }
    let (max, n) = (limits.bumps, bumps(m, limits.bump_depth));
    if n > max {
        let message = format!(
            "{name} has {n} separately nested chunks (a bumpy road; limit {max}) — extract each chunk into a function of its own"
        );
        at("bumpy-road", Severity::Medium, n, message, m.line);
    }
    let (max, n) = (limits.parameters, m.params);
    if n > max {
        let message =
            format!("{name} takes {n} parameters (limit {max}) — group the ones that travel together into one object");
        at("parameters", Severity::Low, n, message, m.line);
    }
    let max = limits.operators;
    for &(line, n) in m.conditions.iter().filter(|(_, n)| *n > max) {
        let message = format!(
            "a condition in {name} has {n} boolean operators (limit {max}) — name it: extract it into a well-named variable or function"
        );
        at("conditional", Severity::Low, n, message, line);
    }
    out
}

/// The measures the health score reads; the worst condition stands for them all.
fn measured(file: &SourceFile, m: &Tally, bump_depth: u64) -> Output {
    let measures = Measures {
        complexity: m.complexity,
        nesting: m.nesting,
        bumps: bumps(m, bump_depth),
        params: m.params,
        condition_operators: m.conditions.iter().map(|(_, n)| *n).max().unwrap_or(0),
        lines: m.lines,
        duplicated: 0,
    };
    Output::Measured { file: file.rel.clone(), key: m.name.clone(), owner: m.owner.clone(), line: m.line, measures }
}

/// The outermost control blocks that nest `depth` deep or more.
fn bumps(m: &Tally, depth: u64) -> u64 {
    m.chunks.iter().filter(|d| **d >= depth).fold(0, |n, _| n.saturating_add(1))
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_per_rule;
