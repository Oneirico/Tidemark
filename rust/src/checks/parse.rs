//! `parse` (ADR-0003 §2.2): a file that does not parse, or overruns its parse
//! budget, is a finding, not a pass. One per file; the key names the file.
use super::context::Ctx;
use super::{Check, Output};

pub struct Parse;

impl Check for Parse {
    fn id(&self) -> &'static str {
        "parse"
    }
    fn title(&self) -> &'static str {
        "Files that do not parse"
    }
    fn description(&self) -> &'static str {
        "A file with syntax errors, or one that takes too long to parse, is reported: every other check reads its tree, and a tree with errors is a guess."
    }
    fn per_file(&self) -> bool {
        true
    }
    fn validate(&self, _settings: &serde_json::Map<String, serde_json::Value>) -> Result<(), String> {
        Err("stub: lang agent fills this in".to_owned())
    }
    fn run(&self, _ctx: &Ctx, _settings: &serde_json::Map<String, serde_json::Value>) -> Vec<Output> {
        Vec::new()
    }
}
