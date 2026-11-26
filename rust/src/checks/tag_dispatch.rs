//! `tag-dispatch`: not yet rebuilt (#61, step 2). The JavaScript at
//! src/checks/ is the reference for what it finds (ADR-0003 §2.6).
use super::context::Ctx;
use super::{Check, Output};

pub struct TagDispatch;

impl Check for TagDispatch {
    fn id(&self) -> &'static str {
        "tag-dispatch"
    }
    fn title(&self) -> &'static str {
        "Build on an interface, not on a tag"
    }
    fn description(&self) -> &'static str {
        "One vocabulary of tags switched on across files (`kind === \"a\"`, `switch (lang)`, per-member tables), graded by how far it has spread."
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
