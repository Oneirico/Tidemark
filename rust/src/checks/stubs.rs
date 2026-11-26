//! `stubs`: not yet rebuilt (#61, step 2). The JavaScript at
//! src/checks/ is the reference for what it finds (ADR-0003 §2.6).
use super::context::Ctx;
use super::{Check, Output};

pub struct Stubs;

impl Check for Stubs {
    fn id(&self) -> &'static str {
        "stubs"
    }
    fn title(&self) -> &'static str {
        "No scaffolding left in runtime code"
    }
    fn description(&self) -> &'static str {
        "TODO/FIXME markers, not-implemented raises, empty Python bodies and placeholder text in runtime code."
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
