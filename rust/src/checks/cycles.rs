//! `cycles`: import cycles (#20). Modules in a cycle cannot be understood,
//! tested or extracted apart; `layers` catches a declared direction, but a
//! cycle can form between modules no rule names.
//!
//! The graph holds only imports that bind when the module loads (`Binds::Load`):
//! `import type` is erased, a dynamic `import()` is lazy, and an import inside
//! a function or under `if TYPE_CHECKING:` is the established way to break a
//! cycle. A language whose pack names no module for a file is not followed,
//! nor one whose files may load each other in a loop by design (Bash).
//!
//! Where a file declares the modules nested in it (Rust's `mod x;`), an
//! import between a module and one nested in it is no edge: the child sees
//! its parent's private items, and the parent says which of its children's
//! it shows (`pub use`), so the two are one unit. A loop between modules
//! that do not nest — siblings, cousins — is a cycle like any other. A path
//! that goes on into an item (`crate::a::f`) lands on the nearest module
//! above it that a file is.
//!
//! Each strongly connected component is ONE finding, keyed by its sorted
//! members, so the same cycle is the same finding however it is entered.
//! `level: "dir"` folds files into their directories first.
use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::context::{Ctx, SourceFile};
use super::fields::{Object, Problems, list};
use super::finding::{Finding, Severity};
use super::{Check, Output, parallel};
use crate::lang::modules::{Binds, Modules, dirname, imports_of, join};

#[cfg(test)]
mod tests;

pub struct Cycles;

type Graph = BTreeMap<String, BTreeSet<String>>;

struct Settings {
    dirs: bool,
    roots: Vec<String>,
}

fn settings(object: &Object) -> Result<Settings, String> {
    let mut p = Problems::default();
    p.unknown(object, &["level", "pythonRoots"], "");
    let dirs = p.one_of(object, "level", &["file", "dir"], "").as_deref() == Some("dir");
    let roots = p.strings(object, "pythonRoots", "").unwrap_or_default();
    p.into_result(Settings { dirs, roots })
}

impl Check for Cycles {
    fn id(&self) -> &'static str {
        "cycles"
    }
    fn title(&self) -> &'static str {
        "No import cycles"
    }
    fn description(&self) -> &'static str {
        "Modules that import each other, directly or round a loop — one finding per cycle."
    }
    fn reads(&self) -> super::Reads {
        super::Reads::Code(&[super::Need::CYCLES])
    }
    fn per_file(&self) -> bool {
        false
    }
    fn validate(&self, settings: &serde_json::Map<String, serde_json::Value>) -> Result<(), String> {
        self::settings(settings).map(|_| ())
    }
    fn settings(&self) -> serde_json::Value {
        serde_json::json!({
            "level": { "enum": ["file", "dir"], "description": "Find cycles between files (default) or between directories." },
            "pythonRoots": list("Directories absolute Python imports resolve against, e.g. \"src\"."),
        })
    }
    fn run(&self, ctx: &Ctx, settings: &serde_json::Map<String, serde_json::Value>) -> Vec<Output> {
        let Ok(settings) = self::settings(settings) else { return Vec::new() };
        let source: Vec<(String, &SourceFile)> = ctx
            .files
            .iter()
            .filter(|f| !f.is_test)
            .filter_map(|f| Some((f.pack.caps.modules.filter(|m| m.cycles)?.module_id?(&f.rel), f)))
            .collect();
        let mut where_ = HashMap::new();
        for (id, f) in &source {
            where_.entry(id.as_str()).or_insert(f.rel.as_str());
        }
        let ids: BTreeSet<&str> = where_.keys().copied().collect();
        let mut graph = Graph::new();
        let found = parallel::map(&source, 16, ctx.workers, |(id, f)| edges(f, id, &settings.roots, &ids));
        for ((id, _), edges) in source.iter().zip(found) {
            graph.entry(id.clone()).or_default().extend(edges);
        }
        let graph = if settings.dirs { fold(&graph) } else { graph };
        let what = if settings.dirs { "directories" } else { "modules" };
        strongly_connected(&graph).into_iter().map(|members| Output::Finding(cycle(&members, &where_, what))).collect()
    }
}

fn cycle(members: &[String], where_: &HashMap<&str, &str>, what: &str) -> Finding {
    let first = members.first().map(String::as_str).unwrap_or_default();
    let file = where_.get(first).copied().unwrap_or(first);
    let list = members.join(", ");
    // Sorted, not in import order: the finding is the set, however it is entered.
    let message = format!("{} {what} import each other in a loop: {list}", members.len());
    let mut f = Finding::new("cycles", "cycle", Severity::Medium, file, 0, &members.join(","), &message);
    f.measure = u64::try_from(members.len()).ok();
    f
}

/// The modules `file` (node `id`) imports at load, among `ids`.
fn edges(file: &SourceFile, id: &str, roots: &[String], ids: &BTreeSet<&str>) -> BTreeSet<String> {
    let (Some(cap), Some(tree)) = (file.pack.caps.modules, file.parsed().tree.as_ref()) else { return BTreeSet::new() };
    let mut out = BTreeSet::new();
    for import in imports_of(file.pack, &file.rel, tree, &file.text) {
        if import.binds != Binds::Load {
            continue;
        }
        // `from . import data` imports the module `data`, not a name of the
        // package's `__init__` (#120); a name no module is comes from the package.
        let subs: Vec<String> = import.submodules.iter().filter_map(|s| node(cap, s, &file.rel, roots, ids)).collect();
        let whole = subs.len() < import.submodules.len() || subs.is_empty();
        let package = if whole { node(cap, &import.target, &file.rel, roots, ids) } else { None };
        let nested = |t: &String| cap.declares.is_some() && (within(t, id) || within(id, t));
        out.extend(subs.into_iter().chain(package).filter(|t| t != id && !nested(t)));
    }
    out
}

/// The node of the graph `target` names, imported from `rel`: a relative
/// target names one file; an absolute one is tried under each source root,
/// and a package outside them is not a node.
fn node(cap: &Modules, target: &str, rel: &str, roots: &[String], ids: &BTreeSet<&str>) -> Option<String> {
    match (cap.relative)(target, rel) {
        Some(path) if cap.items && !path.contains("**") => {
            let mut at = path.as_str();
            while !ids.contains(at) && !at.is_empty() {
                at = dirname(at);
            }
            (!at.is_empty()).then(|| at.to_owned())
        }
        Some(path) => ids.contains(path.as_str()).then_some(path),
        None => (cap.rooted)(target)
            .and_then(|tail| roots.iter().map(|r| join(r, &tail)).find(|c| ids.contains(c.as_str()))),
    }
}

/// Whether module `inner` is nested in module `outer`.
fn within(inner: &str, outer: &str) -> bool {
    inner.strip_prefix(outer).is_some_and(|rest| rest.starts_with('/'))
}

/// Each node folded into its directory; an edge within one directory is dropped.
fn fold(graph: &Graph) -> Graph {
    let mut out = Graph::new();
    for (v, ws) in graph {
        let dv = dir_of(v);
        let entry = out.entry(dv.clone()).or_default();
        entry.extend(ws.iter().map(|w| dir_of(w)).filter(|dw| *dw != dv));
    }
    out
}

fn dir_of(id: &str) -> String {
    let dir = dirname(id);
    if dir.is_empty() { ".".to_owned() } else { dir.to_owned() }
}

/// Tarjan's algorithm, iterative: the strongly connected components with more
/// than one member, each sorted.
fn strongly_connected(graph: &Graph) -> Vec<Vec<String>> {
    let mut t = Tarjan::default();
    for start in graph.keys() {
        if !t.index.contains_key(start.as_str()) {
            t.visit(graph, start);
        }
    }
    t.out
}

#[derive(Default)]
struct Tarjan<'g> {
    next: usize,
    index: HashMap<&'g str, usize>,
    low: HashMap<&'g str, usize>,
    stack: Vec<&'g str>,
    on_stack: BTreeSet<&'g str>,
    out: Vec<Vec<String>>,
}

impl<'g> Tarjan<'g> {
    fn enter(&mut self, v: &'g str) {
        self.index.insert(v, self.next);
        self.low.insert(v, self.next);
        self.next += 1;
        self.stack.push(v);
        self.on_stack.insert(v);
    }

    fn low_of(&self, v: &str) -> usize {
        self.low.get(v).copied().unwrap_or(usize::MAX)
    }

    fn visit(&mut self, graph: &'g Graph, start: &'g str) {
        let successors = |v: &str| -> Vec<&'g str> { graph.get(v).into_iter().flatten().map(String::as_str).collect() };
        self.enter(start);
        let mut work: Vec<(&'g str, Vec<&'g str>, usize)> = vec![(start, successors(start), 0)];
        while let Some(frame) = work.last_mut() {
            let v = frame.0;
            let next = frame.1.get(frame.2).copied();
            frame.2 += 1;
            if let Some(w) = next {
                if !self.index.contains_key(w) {
                    self.enter(w);
                    work.push((w, successors(w), 0));
                } else if self.on_stack.contains(w) {
                    let low = self.low_of(v).min(self.index.get(w).copied().unwrap_or(usize::MAX));
                    self.low.insert(v, low);
                }
                continue;
            }
            work.pop();
            if let Some((u, _, _)) = work.last() {
                let low = self.low_of(u).min(self.low_of(v));
                self.low.insert(u, low);
            }
            if self.low.get(v) == self.index.get(v) {
                self.pop_component(v);
            }
        }
    }

    fn pop_component(&mut self, root: &str) {
        let mut members = Vec::new();
        while let Some(w) = self.stack.pop() {
            self.on_stack.remove(w);
            members.push(w.to_owned());
            if w == root {
                break;
            }
        }
        if members.len() > 1 {
            members.sort();
            self.out.push(members);
        }
    }
}
