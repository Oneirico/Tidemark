//! `complexity`: not yet rebuilt (#61, step 2). The JavaScript at
//! src/checks/ is the reference for what it finds (ADR-0003 §2.6).
use super::context::Ctx;
use super::{Check, Output};

pub struct Complexity;

impl Check for Complexity {
    fn id(&self) -> &'static str {
        "complexity"
    }
    fn title(&self) -> &'static str {
        "Functions stay simple enough to change safely"
    }
    fn description(&self) -> &'static str {
        "Per function in TS/JS, Python and Julia: cyclomatic complexity, nesting depth, bumpy roads (several nested chunks), too many parameters, and conditions with many boolean operators. A function over a limit fails again when it gets worse."
    }
    fn per_file(&self) -> bool {
        true
    }
    fn validate(&self, settings: &serde_json::Map<String, serde_json::Value>) -> Result<(), String> {
        match settings.keys().next() {
            Some(key) => Err(format!("{key}: unknown setting")),
            None => Ok(()),
        }
    }
    fn run(&self, _ctx: &Ctx, _settings: &serde_json::Map<String, serde_json::Value>) -> Vec<Output> {
        Vec::new()
    }
}
