//! `escape-hatches`: not yet rebuilt (#61, step 2). The JavaScript at
//! src/checks/ is the reference for what it finds (ADR-0003 §2.6).
use super::context::Ctx;
use super::{Check, Output};

pub struct EscapeHatches;

impl Check for EscapeHatches {
    fn id(&self) -> &'static str {
        "escape-hatches"
    }
    fn title(&self) -> &'static str {
        "Escape hatches are counted"
    }
    fn description(&self) -> &'static str {
        "Lint and type suppressions, skipped and focused tests, `any` — counted per file, ratcheted so the count only falls."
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
