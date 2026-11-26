//! `hidden-unicode`: not yet rebuilt (#61, step 2). The JavaScript at
//! src/checks/ is the reference for what it finds (ADR-0003 §2.6).
use super::context::Ctx;
use super::{Check, Output};

pub struct HiddenUnicode;

impl Check for HiddenUnicode {
    fn id(&self) -> &'static str {
        "hidden-unicode"
    }
    fn title(&self) -> &'static str {
        "No hidden characters in code or agent instructions"
    }
    fn description(&self) -> &'static str {
        "Bidirectional overrides, Unicode tag characters and zero-width characters — in source and in agent instruction files."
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
