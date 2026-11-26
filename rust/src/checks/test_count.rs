//! `test-count`: not yet rebuilt (#61, step 2). The JavaScript at
//! src/checks/ is the reference for what it finds (ADR-0003 §2.6).
use super::context::Ctx;
use super::{Check, Output};

pub struct TestCount;

impl Check for TestCount {
    fn id(&self) -> &'static str {
        "test-count"
    }
    fn title(&self) -> &'static str {
        "Tests are not quietly removed"
    }
    fn description(&self) -> &'static str {
        "Each test file's count of test definitions is a floor: it may rise, and a fall fails until recorded."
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
