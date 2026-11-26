//! `source-pins`: not yet rebuilt (#61, step 2). The JavaScript at
//! src/checks/ is the reference for what it finds (ADR-0003 §2.6).
use super::context::Ctx;
use super::{Check, Output};

pub struct SourcePins;

impl Check for SourcePins {
    fn id(&self) -> &'static str {
        "source-pins"
    }
    fn title(&self) -> &'static str {
        "Tests call the code, not read it"
    }
    fn description(&self) -> &'static str {
        "A test that asserts one production file's text contains something — a pin on its spelling, not its behaviour."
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
