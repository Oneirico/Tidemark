//! `layers`: not yet rebuilt (#61, step 2). The JavaScript at
//! src/checks/ is the reference for what it finds (ADR-0003 §2.6).
use super::context::Ctx;
use super::{Check, Output};

pub struct Layers;

impl Check for Layers {
    fn id(&self) -> &'static str {
        "layers"
    }
    fn title(&self) -> &'static str {
        "Layers are kept apart"
    }
    fn description(&self) -> &'static str {
        "Imports that cross a layer boundary the repository declares in its config."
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
