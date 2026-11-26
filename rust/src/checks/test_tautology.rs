//! `test-tautology`: not yet rebuilt (#61, step 2). The JavaScript at
//! src/checks/ is the reference for what it finds (ADR-0003 §2.6).
use super::context::Ctx;
use super::{Check, Output};

pub struct TestTautology;

impl Check for TestTautology {
    fn id(&self) -> &'static str {
        "test-tautology"
    }
    fn title(&self) -> &'static str {
        "Tests can fail"
    }
    fn description(&self) -> &'static str {
        "Assertions of an expression against itself, of a constant against its own literal, and golden fixtures a test regenerates when missing."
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
