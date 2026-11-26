//! `test-sleeps`: not yet rebuilt (#61, step 2). The JavaScript at
//! src/checks/ is the reference for what it finds (ADR-0003 §2.6).
use super::context::Ctx;
use super::{Check, Output};

pub struct TestSleeps;

impl Check for TestSleeps {
    fn id(&self) -> &'static str {
        "test-sleeps"
    }
    fn title(&self) -> &'static str {
        "Tests wait for conditions, not for time"
    }
    fn description(&self) -> &'static str {
        "Fixed sleeps in tests: setTimeout promises, sleep(), waitForTimeout(), time.sleep()."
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
