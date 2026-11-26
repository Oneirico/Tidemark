//! `dark-tests`: not yet rebuilt (#61, step 2). The JavaScript at
//! src/checks/ is the reference for what it finds (ADR-0003 §2.6).
use super::context::Ctx;
use super::{Check, Output};

pub struct DarkTests;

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
