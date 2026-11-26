//! `cycles`: not yet rebuilt (#61, step 2). The JavaScript at
//! src/checks/ is the reference for what it finds (ADR-0003 §2.6).
use super::context::Ctx;
use super::{Check, Output};

pub struct Cycles;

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
    fn per_file(&self) -> bool {
        false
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
