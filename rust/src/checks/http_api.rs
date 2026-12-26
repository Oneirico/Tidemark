//! `http-api` (#202): the design of an HTTP API, judged from the routes the
//! code registers. What the published guidelines agree on and a registration
//! decides: its method, its path, and what the handler written in it does
//! with the request body.
//!
//! - `crud-verb`, `unsafe-get`, `action`, `post-to-item`, `trailing-slash`,
//!   `get-with-body`, `unchecked-body`: one route each (`rules.rs`);
//! - `mixed-case`: the paths of the whole repository, where they join words
//!   in more than one way;
//! - `undescribed`: routes, and no OpenAPI description of them.
//!
//! Whether a description is well-formed is a contract linter's, imported as
//! SARIF; this reads the code, where a linter of the description sees
//! nothing. What a registration looks like is the pack's (`routes`). A route
//! that serves a page is not an API's, and tests are not read.
use std::collections::BTreeMap;

use serde_json::{Map, Value};

use super::context::{Ctx, SourceFile};
use super::fields::{Problems, integer, list};
use super::finding::{Finding, Severity};
use super::glob::matches_any;
use super::{Check, Output};
use crate::lang::routes::{Route, Served};

mod paths;
mod rules;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_described;
#[cfg(test)]
mod tests_routes;

pub struct HttpApi;

const ID: &str = "http-api";
const IGNORE: &str = "ignore";
const ALLOW: &str = "allow";
const DESCRIPTIONS: &str = "descriptions";
const MIN_ROUTES: &str = "minRoutes";
const RULES: &[&str] = &[
    "crud-verb",
    "unsafe-get",
    "action",
    "post-to-item",
    "get-with-body",
    "unchecked-body",
    "trailing-slash",
    "mixed-case",
    "undescribed",
];

/// Below this many routes a repository answers a probe or a hook, and has no
/// API to describe.
const DEFAULT_MIN_ROUTES: u64 = 3;

impl Check for HttpApi {
    fn id(&self) -> &'static str {
        ID
    }
    fn title(&self) -> &'static str {
        "An HTTP API names resources, uses the methods, and is described"
    }
    fn description(&self) -> &'static str {
        "Routes whose path holds a verb or an action, a GET that changes or reads a body, a POST to one item, a request body handed on unchecked, paths in mixed case; and routes with no OpenAPI description."
    }
    fn reads(&self) -> super::Reads {
        super::Reads::Code(&[super::Need::ROUTES])
    }
    fn per_file(&self) -> bool {
        false
    }
    fn validate(&self, settings: &Map<String, Value>) -> Result<(), String> {
        let mut problems = Problems::default();
        problems.unknown(settings, &[IGNORE, ALLOW, DESCRIPTIONS, MIN_ROUTES], "");
        problems.strings(settings, ALLOW, "");
        problems.strings(settings, DESCRIPTIONS, "");
        for rule in problems.strings(settings, IGNORE, "").unwrap_or_default() {
            if !RULES.contains(&rule.as_str()) {
                problems.add(IGNORE, &format!("{rule} is not a rule ({})", RULES.join(", ")));
            }
        }
        if settings.get(MIN_ROUTES).is_some_and(|v| !v.as_u64().is_some_and(|n| n >= 1)) {
            problems.add(MIN_ROUTES, "must be an integer of at least 1");
        }
        problems.into_result(())
    }
    fn settings(&self) -> Value {
        serde_json::json!({
            IGNORE: {
                "type": "array",
                "items": { "enum": RULES },
                "description": "Rules this repository does not hold its API to.",
            },
            ALLOW: list("Words a path may open a part with, where the API takes them by design (`approve`, `search`): no `crud-verb`, `unsafe-get` or `action` for them."),
            DESCRIPTIONS: list("Globs of the files that describe the API, where none is named `openapi.*` or `swagger.*` (`api/contract.yaml`, `spec/**/*.tsp`)."),
            MIN_ROUTES: integer(1, "How many routes make an API that `undescribed` asks a description of (default 3)."),
        })
    }
    fn run(&self, ctx: &Ctx, settings: &Map<String, Value>) -> Vec<Output> {
        let strings = |key: &str| -> Vec<String> {
            let list = settings.get(key).and_then(Value::as_array).into_iter().flatten();
            list.filter_map(Value::as_str).map(str::to_owned).collect()
        };
        let (ignore, allow) = (strings(IGNORE), strings(ALLOW));
        let sources: Vec<&SourceFile> = ctx.files.iter().filter(|f| !f.is_test).collect();
        let read = ctx.each(&sources, served);
        let files: Vec<(&SourceFile, Served)> = sources.into_iter().zip(read).collect();
        let enforced = files.iter().any(|(_, s)| s.enforces);
        let mut out = Vec::new();
        for (file, route) in routes(&files) {
            for found in rules::judge(route, &allow, enforced) {
                let key = keyed(route, &found.part);
                out.push(Finding::new(ID, found.rule, found.severity, &file.rel, line(route), &key, &found.message));
            }
        }
        out.extend(mixed(&files));
        let min = settings.get(MIN_ROUTES).and_then(Value::as_u64).unwrap_or(DEFAULT_MIN_ROUTES);
        out.extend(undescribed(ctx, &files, &strings(DESCRIPTIONS), min));
        out.into_iter().filter(|f| !ignore.contains(&f.rule)).map(Output::Finding).collect()
    }
}

fn served(file: &SourceFile) -> Served {
    let read = file.pack.caps.routes.zip(file.parsed().tree.as_ref());
    read.map(|(cap, tree)| (cap.served)(tree, &file.text)).unwrap_or_default()
}

/// The API's routes, each with its file: one that serves a page is a site's.
fn routes<'f>(files: &'f [(&'f SourceFile, Served)]) -> impl Iterator<Item = (&'f SourceFile, &'f Route)> {
    files.iter().flat_map(|(file, s)| s.routes.iter().filter(|r| !r.page).map(move |r| (*file, r)))
}

fn line(route: &Route) -> u32 {
    u32::try_from(route.row + 1).unwrap_or(u32::MAX)
}

/// A route's key, and the part of its path a finding is about.
fn keyed(route: &Route, part: &str) -> String {
    let name = format!("{} {}", route.method, route.path);
    if part.is_empty() { name } else { format!("{name}|{part}") }
}

/// The fixed parts of `route`'s path.
fn fixed(route: &Route) -> impl Iterator<Item = &str> {
    paths::segments(&route.path).into_iter().filter_map(|part| match part {
        paths::Segment::Fixed(fixed) => Some(fixed),
        _ => None,
    })
}

/// `mixed-case`: each multi-word part of a path that is not in the case most
/// of the repository's are in. The parts are counted once each, however many
/// routes share one; a tie goes to the first of kebab, camel, snake.
fn mixed(files: &[(&SourceFile, Served)]) -> Vec<Finding> {
    let cases: BTreeMap<&str, paths::Case> =
        routes(files).flat_map(|(_, r)| fixed(r)).filter_map(|part| Some((part, paths::case_of(part)?))).collect();
    let count = |case: paths::Case| cases.values().filter(|c| **c == case).count();
    let Some(most) = paths::Case::ALL.into_iter().rev().max_by_key(|c| count(*c)) else { return Vec::new() };
    let odd = |part: &str| cases.get(part).copied().filter(|c| *c != most);
    let mut out = Vec::new();
    for (file, route) in routes(files) {
        for (part, case) in fixed(route).filter_map(|part| Some((part, odd(part)?))) {
            let message = format!(
                "`{} {}`: `{part}` is {}, where {} of this API's {} parts of several words are {}. One API, one case: clients guess a path from the ones they know.",
                route.method,
                route.path,
                case.name(),
                count(most),
                cases.len(),
                most.name()
            );
            let key = keyed(route, part);
            out.push(Finding::new(ID, "mixed-case", Severity::Low, &file.rel, line(route), &key, &message));
        }
    }
    out
}

/// Whether `rel` is an OpenAPI description by its name: `openapi.yaml`,
/// `swagger.json`, `api.openapi.yml`, `swagger-output.json`.
fn description(rel: &str) -> bool {
    let name = rel.rsplit('/').next().unwrap_or(rel).to_ascii_lowercase();
    let Some((stem, extension)) = name.rsplit_once('.') else { return false };
    matches!(extension, "json" | "yaml" | "yml") && (stem.contains("openapi") || stem.contains("swagger"))
}

/// `undescribed`: one finding, at the first file that registers a route.
fn undescribed(ctx: &Ctx, files: &[(&SourceFile, Served)], named: &[String], min: u64) -> Option<Finding> {
    let count = routes(files).count();
    // The first by path, whatever order the files came in: the finding stays put.
    let (first, route) = routes(files).min_by_key(|(f, _)| &f.rel)?;
    let described = files.iter().any(|(_, s)| s.describes || s.enforces)
        || ctx.tree.iter().any(|rel| description(rel) || matches_any(rel, named));
    if described || u64::try_from(count).unwrap_or(u64::MAX) < min {
        return None;
    }
    let holders = files.iter().filter(|(_, s)| s.routes.iter().any(|r| !r.page)).count();
    let message = format!(
        "This repository registers {count} routes in {holders} file(s) and holds no OpenAPI description of them: no `openapi.*` or `swagger.*` file, and no package that generates or serves one. Its clients have nothing to read and a contract linter nothing to check. Generate the description from the routes' schemas, or write `openapi.yaml`; one kept under another name goes in `descriptions`."
    );
    Some(Finding::new(ID, "undescribed", Severity::Medium, &first.rel, line(route), "undescribed", &message))
}
