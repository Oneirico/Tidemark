//! `env`: not yet rebuilt (#61, step 2). The JavaScript at
//! src/checks/ is the reference for what it finds (ADR-0003 §2.6).
use super::context::Ctx;
use super::{Check, Output};

pub struct Env;

impl Check for Env {
    fn id(&self) -> &'static str {
        "env"
    }
    fn title(&self) -> &'static str {
        "The environment is a declared interface"
    }
    fn description(&self) -> &'static str {
        "Env vars read but missing from .env.example; env reads outside the configured config boundary."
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
