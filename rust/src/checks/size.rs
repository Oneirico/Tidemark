//! `size`: not yet rebuilt (#61, step 2). The JavaScript at
//! src/checks/ is the reference for what it finds (ADR-0003 §2.6).
use super::context::Ctx;
use super::{Check, Output};

pub struct Size;

impl Check for Size {
    fn id(&self) -> &'static str {
        "size"
    }
    fn title(&self) -> &'static str {
        "Modules and functions stay small"
    }
    fn description(&self) -> &'static str {
        "Files over the line limit, and functions over the function limit, in Python, TS/JS and Julia. Growth of an over-limit one fails."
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
