//! `config-in-code`: not yet rebuilt (#61, step 2). The JavaScript at
//! src/checks/ is the reference for what it finds (ADR-0003 §2.6).
use super::context::Ctx;
use super::{Check, Output};

pub struct ConfigInCode;

impl Check for ConfigInCode {
    fn id(&self) -> &'static str {
        "config-in-code"
    }
    fn title(&self) -> &'static str {
        "Configuration kept out of code"
    }
    fn description(&self) -> &'static str {
        "Endpoints, credentials and environment names written into code, and env reads that silently fall back to a deploy-specific value."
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
