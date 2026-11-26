//! `test-assertions`: not yet rebuilt (#61, step 2). The JavaScript at
//! src/checks/ is the reference for what it finds (ADR-0003 §2.6).
use super::context::Ctx;
use super::{Check, Output};

pub struct TestAssertions;

impl Check for TestAssertions {
    fn id(&self) -> &'static str {
        "test-assertions"
    }
    fn title(&self) -> &'static str {
        "Every test asserts something"
    }
    fn description(&self) -> &'static str {
        "Tests with no assertion, or only assertions that cannot fail usefully."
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
