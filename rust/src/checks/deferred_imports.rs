//! `deferred-imports` (#14). An import inside a function is usually there to
//! dodge an import cycle, or to hide a dependency the module should not have.
//! `cycles` reads what loads, so the deferred import keeps the tangle out of
//! sight — correctly, for what loads. The cure is to move the shared piece
//! down a layer, not to make `cycles` follow the import, so what is ratcheted
//! is the count: one finding per import, keyed by file and module, so a file's
//! count of each module may only fall.
//!
//! Test files are not read: a test imports inside itself to patch first or to
//! test an import, and the debt is in the code that ships. A lazy import of a
//! heavy optional dependency is deliberate; `allow` names it with the reason.
use serde_json::{Map, Value};

use super::context::Ctx;
use super::fields::{Object, Problems};
use super::finding::{Finding, Severity};
use super::{Check, Output};
use crate::lang::modules::{Import, local_imports_of};

pub struct DeferredImports;

const ID: &str = "deferred-imports";
const KEYS: &[&str] = &["module", "because"];

/// A module a repository imports lazily on purpose. Its reason is required
/// and read by people, not by the check.
struct Allowed {
    module: String,
}

impl Allowed {
    /// The module, or one of its submodules: `torch` allows `torch.nn`.
    fn covers(&self, module: &str) -> bool {
        module.strip_prefix(self.module.as_str()).is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
    }
}

fn read(settings: &Map<String, Value>) -> Result<Vec<Allowed>, String> {
    let mut p = Problems::default();
    p.unknown(settings, &["allow"], "");
    let mut out = Vec::new();
    if let Some(value) = settings.get("allow") {
        match value.as_array() {
            Some(list) => {
                for (n, entry) in list.iter().enumerate() {
                    let at = format!("allow[{n}]");
                    match entry.as_object() {
                        Some(object) => out.extend(allowed(&mut p, object, &at)),
                        None => p.add(&at, "must be an object"),
                    }
                }
            }
            None => p.add("allow", "must be an array"),
        }
    }
    p.into_result(out)
}

/// An entry with a module and a reason; an allowance without its reason is
/// a waiver nobody can review.
fn allowed(p: &mut Problems, object: &Object, at: &str) -> Option<Allowed> {
    p.unknown(object, KEYS, at);
    let mut present = |key: &str| {
        let value = p.string(object, key, at);
        match value.as_deref().map(str::trim) {
            Some("") => p.add(&format!("{at}.{key}"), "must not be empty"),
            None if !object.contains_key(key) => p.add(&format!("{at}.{key}"), "is required"),
            _ => {}
        }
        value.filter(|v| !v.trim().is_empty())
    };
    let module = present("module");
    present("because")?;
    Some(Allowed { module: module?.trim().to_owned() })
}

/// The modules an import names: its target, or for `from . import a, b`,
/// whose target is only dots, each of `.a` and `.b`.
fn modules(import: Import) -> Vec<String> {
    if import.target.trim_start_matches('.').is_empty() && !import.submodules.is_empty() {
        import.submodules
    } else {
        vec![import.target]
    }
}

impl Check for DeferredImports {
    fn id(&self) -> &'static str {
        ID
    }
    fn title(&self) -> &'static str {
        "Imports are at the top of the module"
    }
    fn description(&self) -> &'static str {
        "Imports inside a function, counted per file and module so the count can only fall: each hides a dependency, often a cycle."
    }
    fn per_file(&self) -> bool {
        true
    }
    fn by_chunk(&self) -> bool {
        true
    }
    fn validate(&self, settings: &Map<String, Value>) -> Result<(), String> {
        read(settings).map(|_| ())
    }
    fn settings(&self) -> Value {
        serde_json::json!({
            "allow": {
                "type": "array",
                "description": "Modules imported inside functions on purpose (a heavy optional dependency), each with the reason; a module allows its submodules.",
                "items": {
                    "type": "object",
                    "properties": {
                        "module": { "type": "string", "minLength": 1, "description": "A module as imported: `torch`, `.plugins`." },
                        "because": { "type": "string", "minLength": 1, "description": "Why it is imported lazily." },
                    },
                    "required": ["module", "because"],
                    "additionalProperties": false,
                },
            },
        })
    }
    fn run(&self, ctx: &Ctx, settings: &Map<String, Value>) -> Vec<Output> {
        let allow = read(settings).unwrap_or_default();
        let mut out = Vec::new();
        for file in ctx.files.iter().filter(|f| !f.is_test) {
            let Some(tree) = &file.parsed().tree else { continue };
            for import in local_imports_of(file.pack, &file.rel, tree, &file.text) {
                let line = u32::try_from(import.line.saturating_add(1)).unwrap_or(u32::MAX);
                for module in modules(import).into_iter().filter(|m| !allow.iter().any(|a| a.covers(m))) {
                    let message = format!(
                        "{module} is imported inside a function: a deferred import hides a dependency, often a cycle — move what both sides need down a layer and import it at the top, or allow it with the reason"
                    );
                    let f = Finding::new(ID, "deferred-import", Severity::Low, &file.rel, line, &module, &message);
                    out.push(Output::Finding(f));
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests;
