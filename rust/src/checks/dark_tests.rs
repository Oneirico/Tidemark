//! `dark-tests` (#41). A test skipped unless an environment variable is set
//! runs only where someone sets it. When no CI file names that variable, it
//! runs nowhere — green forever, guarding nothing between the manual runs
//! somebody remembers. The first adopter had more than a hundred, its
//! tenant-isolation proofs among them, behind one variable no workflow set.
//!
//! A gate is a skip whose condition holds when a variable is UNSET:
//! `{ skip: !DB }`, `skipif(not os.environ.get("X"))`, `pytestmark = …`,
//! `if not X: pytest.skip(…)`, Julia's `if haskey(ENV, "X")` around its tests.
//! The condition is read from the tree (`unset`), through the file's own
//! assignments (`const DB = process.env.X`, `const skipDb = !DB && "…"`) and
//! names other test modules bind. "Set in CI" means some CI file — the
//! workflows, and whatever runner scripts the repository lists in `ci` —
//! names the variable (ADR-0002 §2.1). Keyed by the variable; the measure is
//! the number of tests behind it.
use std::collections::{BTreeMap, BTreeSet, HashMap};

use tree_sitter::{Node, Tree};

use super::context::{Ctx, SourceFile};
use super::fields::list;
use super::finding::{Finding, Severity};
use super::{Check, Output, parallel};
use crate::lang::captures;
use crate::lang::gates::{Gates, Value};

pub(super) mod ci;
#[cfg(test)]
mod tests;

pub struct DarkTests;

type Vars = BTreeSet<String>;
/// Per test module (by stem), the names it binds at its top level to
/// environment values.
type Exports = HashMap<String, HashMap<String, Vars>>;

// Set by the CI platform itself: a test gated on one of these runs in CI by construction.
fn platform(name: &str) -> bool {
    matches!(name, "CI" | "GITLAB_CI" | "CIRCLECI" | "BUILDKITE" | "TF_BUILD" | "JENKINS_URL")
        || ["GITHUB_", "RUNNER_"].iter().any(|p| name.strip_prefix(p).is_some_and(|rest| !rest.is_empty()))
}

impl Check for DarkTests {
    fn id(&self) -> &'static str {
        "dark-tests"
    }
    fn title(&self) -> &'static str {
        "Tests run somewhere"
    }
    fn description(&self) -> &'static str {
        "Tests skipped unless an environment variable is set that no CI file names — they run nowhere."
    }
    fn reads(&self) -> super::Reads {
        super::Reads::Code(&[super::Need::SKIPS])
    }
    fn per_file(&self) -> bool {
        false
    }
    fn validate(&self, settings: &serde_json::Map<String, serde_json::Value>) -> Result<(), String> {
        for (key, value) in settings {
            match key.as_str() {
                "ci" => {
                    ci::strings(value).ok_or_else(|| "ci: must be an array of strings".to_owned())?;
                }
                _ => return Err(format!("{key}: unknown setting")),
            }
        }
        Ok(())
    }
    fn settings(&self) -> serde_json::Value {
        serde_json::json!({
            "ci": list("Files that set the environment tests run with: CI configuration and runner scripts. Extends the defaults (.github/workflows/** and other CI systems' files)."),
        })
    }
    fn run(&self, ctx: &Ctx, settings: &serde_json::Map<String, serde_json::Value>) -> Vec<Output> {
        let mut globs: Vec<String> = ci::DEFAULT.iter().map(|g| (*g).to_owned()).collect();
        globs.extend(settings.get("ci").and_then(ci::strings).unwrap_or_default());
        let ci = ci::text(ctx, &globs);
        // A flag (`--ignored`) is named by any CI text naming its word:
        // `--include-ignored` runs the same tests.
        let named = |v: &str| platform(v) || ci::names(&ci, v.trim_start_matches('-'));
        let tests: Vec<(&SourceFile, &Gates, &Tree)> = ctx.files.iter().filter_map(gated).collect();
        let exported = parallel::map(&tests, 16, ctx.workers, |(f, g, t)| (stem(&f.rel), exported(f, g, t)));
        let exports: Exports = exported.into_iter().filter(|(_, names)| !names.is_empty()).collect();
        let found = parallel::map(&tests, 16, ctx.workers, |(f, g, t)| gates_in(f, g, t, &exports));
        let mut out = Vec::new();
        for ((file, ..), found) in tests.iter().zip(found) {
            let mut by_var: BTreeMap<String, (u32, u64)> = BTreeMap::new();
            for gate in found {
                if named(&gate.variable) {
                    continue;
                }
                let entry = by_var.entry(gate.variable).or_insert((gate.line, 0));
                entry.1 = entry.1.saturating_add(gate.tests);
            }
            out.extend(
                by_var
                    .into_iter()
                    .map(|(variable, (line, tests))| Output::Finding(finding(file, &variable, line, tests))),
            );
        }
        out
    }
}

fn finding(file: &SourceFile, variable: &str, line: u32, tests: u64) -> Finding {
    let message = format!("{tests} test(s) skip unless {variable} is set, and no CI file sets it — they run nowhere");
    let mut f = Finding::new("dark-tests", "env-gate", Severity::Medium, &file.rel, line, variable, &message);
    f.measure = Some(tests);
    f
}

/// A test file whose language says what a gate is, with its tree.
fn gated(file: &SourceFile) -> Option<(&SourceFile, &'static Gates, &Tree)> {
    let gates = file.pack.caps.gates.filter(|g| file.is_test && g.skips.is_some())?;
    Some((file, gates, file.parsed().tree.as_ref()?))
}

/// A module's name as another test module imports it: `test/db.test.ts` → `db`.
fn stem(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    let bare = name.rfind('.').and_then(|i| name.get(..i)).filter(|b| !b.is_empty()).unwrap_or(name);
    [".test", ".spec"].iter().find_map(|s| bare.strip_suffix(s)).unwrap_or(bare).to_owned()
}

pub(super) struct Gate {
    pub variable: String,
    /// 1-based.
    pub line: u32,
    pub tests: u64,
}

/// What a file's names hold: `values`, the variables a name holds the value
/// of; `flags`, the variables whose absence a name already stands for.
struct Scope<'a> {
    gates: &'a Gates,
    text: &'a str,
    values: HashMap<String, Vars>,
    flags: HashMap<String, Vars>,
    exports: &'a Exports,
}

// Deeper than any condition a person writes; past it, a value is unknown
// rather than a stack overflow.
const DEPTH: usize = 64;

impl Scope<'_> {
    /// The variables whose absence makes `node` falsy.
    fn present(&self, node: Node, depth: usize) -> Vars {
        let Some(depth) = depth.checked_sub(1) else { return Vars::new() };
        match (self.gates.value)(node, self.text) {
            Value::Env(v) => Vars::from([v.to_owned()]),
            Value::Name(n) => self.values.get(n).cloned().unwrap_or_default(),
            Value::Imported { module, name } => self.imported(module, name),
            Value::Not(x) | Value::Missing(x) => self.absent(x, depth),
            Value::Same(x) => self.present(x, depth),
            Value::And(a, b) => &self.present(a, depth) | &self.present(b, depth),
            // A fallback that is itself falsy changes nothing: `X ?? ""`.
            Value::Or(a, b) if self.falsy(b) => self.present(a, depth),
            Value::Or(a, b) if self.falsy(a) => self.present(b, depth),
            Value::Or(a, b) => &self.present(a, depth) & &self.present(b, depth),
            Value::Choose { cond, then, otherwise } => {
                let mut out = if self.falsy(otherwise) { self.present(cond, depth) } else { Vars::new() };
                if self.falsy(then) {
                    out.extend(self.absent(cond, depth));
                }
                out
            }
            _ => Vars::new(),
        }
    }

    /// The variables whose absence makes `node` truthy: whose absence skips.
    fn absent(&self, node: Node, depth: usize) -> Vars {
        let Some(depth) = depth.checked_sub(1) else { return Vars::new() };
        match (self.gates.value)(node, self.text) {
            Value::Unset(v) => Vars::from([v.to_owned()]),
            Value::Name(n) => self.flags.get(n).cloned().unwrap_or_default(),
            Value::Not(x) | Value::Missing(x) => self.present(x, depth),
            Value::Same(x) => self.absent(x, depth),
            // Either side can be the one that skips: err toward reporting.
            Value::And(a, b) | Value::Or(a, b) => &self.absent(a, depth) | &self.absent(b, depth),
            Value::Choose { cond, then, otherwise } => {
                let mut out = if self.falsy(then) { self.present(cond, depth) } else { Vars::new() };
                if self.falsy(otherwise) {
                    out.extend(self.absent(cond, depth));
                }
                out
            }
            _ => Vars::new(),
        }
    }

    fn falsy(&self, node: Node) -> bool {
        matches!((self.gates.value)(node, self.text), Value::Falsy)
    }

    fn imported(&self, module: &str, name: &str) -> Vars {
        let Some(imports) = self.gates.imports else { return Vars::new() };
        let key = stem(&(imports.tail)(module));
        self.exports.get(&key).and_then(|m| m.get(name)).cloned().unwrap_or_default()
    }

    /// Bind each assignment in source order: a flag when its value skips, a
    /// value when it holds an environment variable.
    fn bind(&mut self, tree: &Tree, rel: &str, pack: &crate::lang::Pack) -> Vec<String> {
        let mut top = Vec::new();
        for m in captures(pack, rel, tree, self.text, self.gates.assignments) {
            let (Some(name), Some(value)) = (m.get("name"), m.get("value")) else { continue };
            let name = crate::lang::text_of(&name, self.text).to_owned();
            let skip = self.absent(value, DEPTH);
            if !skip.is_empty() {
                self.flags.insert(name, skip);
                continue;
            }
            let held = self.present(value, DEPTH);
            if !held.is_empty() {
                if at_top(&value, self.gates.top) {
                    top.push(name.clone());
                }
                self.values.insert(name, held);
            }
        }
        top
    }

    /// Names imported from other test modules, with what they hold.
    fn import(&mut self, tree: &Tree, rel: &str, pack: &crate::lang::Pack) {
        let Some(imports) = self.gates.imports else { return };
        for m in captures(pack, rel, tree, self.text, imports.query) {
            let (Some(module), Some(name)) = (m.get("module"), m.get("name")) else { continue };
            let name = crate::lang::text_of(&name, self.text);
            let local = m.get("alias").map_or(name, |a| crate::lang::text_of(&a, self.text));
            let key = stem(&(imports.tail)(crate::lang::text_of(&module, self.text)));
            if let Some(vars) = self.exports.get(&key).and_then(|e| e.get(name)) {
                self.values.insert(local.to_owned(), vars.clone());
            }
        }
    }
}

/// Whether the assignment holding `value` binds at its module's top level.
fn at_top(value: &Node, wrappers: &[&str]) -> bool {
    let mut at = value.parent();
    while let Some(node) = at {
        match node.parent() {
            None => return true,
            Some(up) if wrappers.contains(&node.kind()) => at = Some(up),
            Some(_) => return false,
        }
    }
    false
}

/// The names a test module binds at its top level to environment values.
fn exported(file: &SourceFile, gates: &Gates, tree: &Tree) -> HashMap<String, Vars> {
    let none = Exports::new();
    let mut scope = Scope { gates, text: &file.text, values: HashMap::new(), flags: HashMap::new(), exports: &none };
    let top = scope.bind(tree, &file.rel, file.pack);
    scope.values.into_iter().filter(|(name, _)| top.contains(name)).collect()
}

/// Every gate in a test file.
pub(super) fn gates_in(file: &SourceFile, gates: &Gates, tree: &Tree, exports: &Exports) -> Vec<Gate> {
    let Some(skips) = gates.skips else { return Vec::new() };
    let mut scope = Scope { gates, text: &file.text, values: HashMap::new(), flags: HashMap::new(), exports };
    scope.import(tree, &file.rel, file.pack);
    scope.bind(tree, &file.rel, file.pack);
    let mut out = Vec::new();
    for m in captures(file.pack, &file.rel, tree, &file.text, skips.sites) {
        let Some(cond) = m.get("cond") else { continue };
        let vars = if skips.runs_when_set { scope.present(cond, DEPTH) } else { scope.absent(cond, DEPTH) };
        if vars.is_empty() {
            continue;
        }
        let line = u32::try_from(cond.start_position().row.saturating_add(1)).unwrap_or(u32::MAX);
        let tests = u64::try_from((skips.held)(cond, &file.text)).unwrap_or(u64::MAX);
        // A gate in a helper that skips no test leaves every test running.
        if tests == 0 {
            continue;
        }
        out.extend(vars.into_iter().map(|variable| Gate { variable, line, tests }));
    }
    out
}
