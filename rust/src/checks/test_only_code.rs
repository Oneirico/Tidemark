//! `test-only-code` (#41). A runtime module that tests import and nothing
//! else does is a feature nobody ships, kept alive by its suite — or the
//! remnant of one that moved, still tested where it no longer runs.
//!
//! The graph is the imports of every file whose language says what an import
//! is: a relative module resolves against the importing file; anything else —
//! an alias (`@/lib/x`), a dotted Python module — to the closest file whose
//! path ends with it. To err toward silence, a module is used when any
//! runtime file's import merely ENDS with its name, resolved or not. Entry
//! points are used by definition: framework files (`page`, `route`, `main`,
//! `__main__` …), files that run themselves (a shebang, `if __name__ ==
//! "__main__"`), tooling, files a `package.json` script runs by path, and
//! whatever the repository lists in `entries`. A component file (`.astro`,
//! `.svelte`, `.vue`) uses what its scripts import and is never reported.
//!
//! Where an import names a folder (Go's package), the folder is the module:
//! its manifest (`go.mod`) says which folder an import lands in, one of its
//! tests importing it counts, and it is reported once, at its first file.
//! Only a folder the language keeps private to the repository is judged.
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use super::context::{Ctx, SourceFile};
use super::dark_tests::ci::strings;
use super::fields::list;
use super::finding::{Finding, Scope, Severity};
use super::glob::matches_any;
use super::{Check, Output, parallel};
use crate::lang::component::is_component;
use crate::lang::gates::{Folders, Imports, dirname};
use crate::lang::mounts::{Mount, mounted};
use crate::lang::{captures, text_of, without_extension};

mod scripts;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_go;

pub struct TestOnlyCode;

const ENTRY: &[&str] = &[
    "index",
    "main",
    "__main__",
    "__init__",
    "cli",
    "server",
    "app",
    "page",
    "layout",
    "route",
    "loading",
    "error",
    "not-found",
    "template",
    "default",
    "middleware",
    "instrumentation",
    "conftest",
    "setup",
    "manage",
    "wsgi",
    "asgi",
];

impl Check for TestOnlyCode {
    fn id(&self) -> &'static str {
        "test-only-code"
    }
    fn title(&self) -> &'static str {
        "Production code is used by production"
    }
    fn description(&self) -> &'static str {
        "Runtime modules that tests import and no runtime file does."
    }
    fn reads(&self) -> super::Reads {
        super::Reads::Code(&[super::Need::TEST_IMPORTS])
    }
    fn per_file(&self) -> bool {
        false
    }
    fn validate(&self, settings: &serde_json::Map<String, serde_json::Value>) -> Result<(), String> {
        for (key, value) in settings {
            match key.as_str() {
                "entries" => {
                    strings(value).ok_or_else(|| "entries: must be an array of strings".to_owned())?;
                }
                _ => return Err(format!("{key}: unknown setting")),
            }
        }
        Ok(())
    }
    fn settings(&self) -> serde_json::Value {
        serde_json::json!({
            "entries": list("Runtime files run by something other than an import (a framework, a scheduler): never reported."),
        })
    }
    fn run(&self, ctx: &Ctx, settings: &serde_json::Map<String, serde_json::Value>) -> Vec<Output> {
        let entries = settings.get("entries").and_then(strings).unwrap_or_default();
        let code: Vec<(&SourceFile, &Imports)> =
            ctx.files.iter().filter_map(|f| Some((f, f.pack.caps.gates?.imports?))).collect();
        let mounts = mounts(ctx, &code);
        let graph = Graph::of(&code, &mounts, ctx.workers);
        let scripted = scripts::run_by_scripts(ctx);
        let mut reported = HashSet::new();
        let mut out = Vec::new();
        for (file, imports) in &code {
            let id = node_id(file, imports);
            if scripted.contains(&file.rel) || scripted.contains(&id) {
                continue;
            }
            let Some(tests) = graph.only_tested(file, imports, &entries) else { continue };
            if !reported.insert(id) {
                continue;
            }
            let shown: Vec<&str> = tests.iter().take(2).map(String::as_str).collect();
            let more = if tests.len() > 2 { ", …" } else { "" };
            let message = format!(
                "imported by {} test file(s) ({}{more}) and by no runtime file — delete it, or wire it in",
                tests.len(),
                shown.join(", ")
            );
            let f = Finding::new("test-only-code", "test-only", Severity::Low, &file.rel, 0, "test-only", &message);
            out.push(Output::Finding(f));
        }
        out
    }
}

/// Where each manifest that `Folders` names maps imports, by its file name.
fn mounts(ctx: &Ctx, code: &[(&SourceFile, &Imports)]) -> HashMap<&'static str, Vec<Mount>> {
    let mut out = HashMap::new();
    for folders in code.iter().filter_map(|(_, i)| i.folders) {
        let manifest = folders.manifest;
        out.entry(manifest.file).or_insert_with(|| {
            let read = ctx.read_others(&[manifest.file.to_owned()]);
            read.iter().flat_map(|(rel, text)| (manifest.read)(rel, text)).collect()
        });
    }
    out
}

/// A module's id: its path without extension, a package by its directory.
fn node_id(file: &SourceFile, imports: &Imports) -> String {
    if imports.folders.is_some() {
        return dirname(&file.rel).to_owned();
    }
    let bare = without_extension(file.pack, &file.rel);
    let index = format!("/{}", imports.index);
    bare.strip_suffix(&index).unwrap_or(bare).to_owned()
}

fn last(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

#[derive(Default)]
struct Use {
    tests: BTreeSet<String>,
    runtime: bool,
}

/// Who imports each module, and the last segments any runtime import names.
struct Graph {
    used_by: HashMap<String, Use>,
    mentioned: HashSet<String>,
}

impl Graph {
    fn of(code: &[(&SourceFile, &Imports)], mounts: &HashMap<&str, Vec<Mount>>, workers: usize) -> Graph {
        let ids: HashSet<String> = code.iter().map(|(f, i)| node_id(f, i)).collect();
        let mut by_tail: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for id in &ids {
            by_tail.entry(last(id)).or_default().push(id);
        }
        // Ties go to the first path, whatever order the set gave.
        by_tail.values_mut().for_each(|ids| ids.sort_unstable());
        let mut graph = Graph { used_by: HashMap::new(), mentioned: HashSet::new() };
        // What each file imports, resolved: one file at a time, so spread (#77).
        let resolve = |(file, imports): &(&SourceFile, &Imports)| -> Vec<(Option<String>, String)> {
            let resolve = |spec: &String| match imports.folders {
                Some(folders) => folder(spec, folders, mounts.get(folders.manifest.file), &ids),
                None => target(spec, file, imports, &ids, &by_tail),
            };
            specifiers(file, imports).iter().map(resolve).collect()
        };
        for ((file, imports), targets) in code.iter().zip(parallel::map(code, 16, workers, resolve)) {
            let own = node_id(file, imports);
            for (id, tail) in targets {
                // A module naming itself is no use of it, nor a mention; but
                // a folder's test may import the folder it sits in.
                let own_test = file.is_test && imports.folders.is_some();
                if id.as_ref() == Some(&own) && !own_test {
                    continue;
                }
                if !file.is_test {
                    graph.mentioned.insert(tail);
                }
                let Some(id) = id else { continue };
                let used = graph.used_by.entry(id).or_default();
                if file.is_test {
                    used.tests.insert(file.rel.clone());
                } else {
                    used.runtime = true;
                }
            }
        }
        graph
    }

    /// The test files importing a runtime module only tests import — not an
    /// entry point, not run by name, not running itself.
    fn only_tested(&self, file: &SourceFile, imports: &Imports, entries: &[String]) -> Option<&BTreeSet<String>> {
        if file.is_test || file.scope == Scope::Tooling || matches_any(&file.rel, entries) {
            return None;
        }
        // A router serves a component, and markup names one no script imports.
        if is_component(&file.rel) {
            return None;
        }
        let id = node_id(file, imports);
        if imports.folders.is_some_and(|f| !(f.private)(&id)) {
            return None;
        }
        let used = self.used_by.get(&id).filter(|u| !u.runtime && !u.tests.is_empty())?;
        let name = last(&file.rel);
        let stem = name.rfind('.').and_then(|i| name.get(..i)).unwrap_or(name);
        if ENTRY.contains(&stem) || self.mentioned.contains(last(&id)) || runs_itself(file) {
            return None;
        }
        Some(&used.tests)
    }
}

fn runs_itself(file: &SourceFile) -> bool {
    let main = |l: &String| {
        l.strip_prefix("if")
            .filter(|rest| rest.starts_with(char::is_whitespace))
            .map(|rest| rest.split_whitespace().collect::<String>())
            .is_some_and(|c| c.starts_with("__name__==\"__main__\"") || c.starts_with("__name__=='__main__'"))
    };
    file.raw.first().is_some_and(|l| l.starts_with("#!")) || file.raw.iter().any(main)
}

/// What a file imports, as written; `from pkg import mod` names `pkg.mod` too.
fn specifiers(file: &SourceFile, imports: &Imports) -> BTreeSet<String> {
    let Some(tree) = file.parsed().tree.as_ref() else { return BTreeSet::new() };
    let text = &file.text;
    let mut out = BTreeSet::new();
    for m in captures(file.pack, &file.rel, tree, text, imports.query) {
        let Some(module) = m.get("module").map(|n| text_of(&n, text)) else { continue };
        if let (Some(name), Some(sub)) = (m.get("name"), imports.submodule) {
            out.insert(sub(module, text_of(&name, text)));
        }
        out.insert(module.to_owned());
    }
    out
}

/// The repository module `spec` names from `file`, and the last segment it names.
fn target(
    spec: &str,
    file: &SourceFile,
    imports: &Imports,
    ids: &HashSet<String>,
    by_tail: &BTreeMap<&str, Vec<&str>>,
) -> (Option<String>, String) {
    if let Some(rel) = (imports.relative)(spec, &file.rel) {
        let tail = last(&rel).to_owned();
        return (ids.contains(&rel).then_some(rel), tail);
    }
    let tail = (imports.tail)(spec);
    let name = last(&tail).to_owned();
    let suffix = format!("/{tail}");
    let shared = |id: &str| id.bytes().zip(file.rel.bytes()).take_while(|(a, b)| a == b).count();
    let best = by_tail
        .get(name.as_str())
        .into_iter()
        .flatten()
        .filter(|id| format!("/{id}").ends_with(&suffix))
        .rev()
        .max_by_key(|id| shared(id))
        .map(|id| (*id).to_owned());
    (best, name)
}

/// The folder the manifests map `spec` onto, where the run has it, and the
/// last segment it names. An import no mount answers is another repository's.
fn folder(
    spec: &str,
    folders: &Folders,
    mounts: Option<&Vec<Mount>>,
    ids: &HashSet<String>,
) -> (Option<String>, String) {
    let name = last(spec).to_owned();
    let Some(bare) = (folders.manifest.bare)(spec) else { return (None, name) };
    let mut paths = mounts.into_iter().flatten().filter_map(|m| mounted(m, &bare)).flatten();
    (paths.find(|p| ids.contains(p)), name)
}
