//! `dependencies` (#33): what the code imports against what its manifests
//! declare, with no network.
//!
//!   undeclared       an import of a third-party package that no manifest
//!                    governing the file declares: a transitive dependency
//!                    that happens to be installed, or a name made up, which
//!                    is what slopsquatting registers. The manifests are the
//!                    nearest of the language's kind and those above it (a
//!                    workspace's root declares for its members); a file with
//!                    none above it is not judged.
//!   new-dependency   each direct dependency a manifest declares, report-only:
//!                    the baseline holds today's, so adding one is a visible,
//!                    reviewed step, never a silent one.
//!
//! The pack says which package an import names (`modules`' `packages`): the
//! standard library, a relative path, a URL and a scheme name none. Not
//! judged besides: the repository's own packages and workspace members, a
//! name the repository's code has as a module (Python, Rust), a path a
//! `tsconfig.json` maps (`paths`, `baseUrl`), an import whose failure the
//! code handles (`except ImportError:`), and what `ignore` lists. A dev
//! dependency counts as declared wherever it is imported: telling test code
//! from shipped code by path is a guess, and a wrong guess would fail a
//! correct import.
//!
//! An `undeclared` key names the package and the manifest, never the line.
use std::collections::BTreeSet;

use serde_json::{Map, Value};

use super::context::{Ctx, SourceFile};
use super::fields::{Object, Problems, list};
use super::finding::{Finding, Severity};
use super::glob::matches_any;
use super::{Check, Output};
use crate::lang::packages::packages_of;

mod index;

use index::Index;

pub struct Dependencies;

const ID: &str = "dependencies";

fn ignored(settings: &Object) -> Result<Vec<String>, String> {
    let mut p = Problems::default();
    p.unknown(settings, &["ignore"], "");
    let ignore = p.strings(settings, "ignore", "").unwrap_or_default();
    p.into_result(ignore)
}

impl Check for Dependencies {
    fn id(&self) -> &'static str {
        ID
    }
    fn title(&self) -> &'static str {
        "Imports are declared"
    }
    fn description(&self) -> &'static str {
        "An import of a package no manifest above the file declares, and each direct dependency, so a new one is seen."
    }
    fn reads(&self) -> super::Reads {
        super::Reads::Code(&[super::Need::PACKAGES])
    }
    fn per_file(&self) -> bool {
        false
    }
    fn validate(&self, settings: &Map<String, Value>) -> Result<(), String> {
        ignored(settings).map(|_| ())
    }
    fn settings(&self) -> Value {
        serde_json::json!({
            "ignore": list("Globs over package names never judged: what a bundler or a host provides (`virtual:*` needs none; `$app/*`, `vscode`)."),
        })
    }
    fn run(&self, ctx: &Ctx, settings: &Map<String, Value>) -> Vec<Output> {
        let ignore = ignored(settings).unwrap_or_default();
        let index = Index::read(ctx);
        let files: Vec<&SourceFile> = ctx.files.iter().collect();
        let mut out: Vec<Output> =
            ctx.each(&files, |f| undeclared(f, &index, &ignore)).into_iter().flatten().map(Output::Finding).collect();
        out.extend(new_dependencies(ctx, &index).into_iter().map(Output::Finding));
        out
    }
}

fn undeclared(file: &SourceFile, index: &Index, ignore: &[String]) -> Vec<Finding> {
    let packages = file.pack.caps.modules.and_then(|m| m.packages);
    let (Some(packages), Some(tree)) = (packages, file.parsed().tree.as_ref()) else { return Vec::new() };
    let registry = packages.registry;
    let manifests = index.governing(registry, &file.rel);
    let Some(nearest) = manifests.first() else { return Vec::new() };
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for import in packages_of(file.pack, &file.rel, tree, &file.text) {
        let Some(name) = import.names.first() else { continue };
        let judged = !matches_any(name, ignore)
            && !index.is_alias(&import.target)
            && !(packages.local_names && index.is_local(registry, name))
            && !index.declares(registry, &manifests, &import.names);
        if !judged || !seen.insert(name.clone()) {
            continue;
        }
        let line = u32::try_from(import.line.saturating_add(1)).unwrap_or(u32::MAX);
        out.push(Finding::new(
            ID,
            "undeclared",
            Severity::High,
            &file.rel,
            line,
            &format!("{name}|{}", nearest.rel),
            &format!("imports {name}, which {} does not declare: declare it, or fix the name", nearest.rel),
        ));
    }
    out
}

/// One advisory finding per direct dependency of each manifest the run reads
/// (an excluded one is not): the baseline keeps today's, so a new one shows.
fn new_dependencies(ctx: &Ctx, index: &Index) -> Vec<Finding> {
    let mut out = Vec::new();
    for manifest in index.manifests.iter().filter(|m| ctx.others.binary_search(&m.rel).is_ok()) {
        let mut seen = BTreeSet::new();
        for dep in manifest.deps.iter().filter(|d| seen.insert(d.as_str())) {
            let mut f = Finding::new(
                ID,
                "new-dependency",
                Severity::Low,
                &manifest.rel,
                0,
                dep,
                &format!(
                    "depends on {dep} directly: a new dependency is a supply-chain grant, reviewed before it lands"
                ),
            );
            f.advisory = true;
            out.push(f);
        }
    }
    out
}

#[cfg(test)]
mod tests;
