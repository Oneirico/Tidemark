//! One module per check. A check is a pure function of the files it is given.
pub mod context;
pub mod finding;
pub mod parse;

use context::Ctx;
use finding::Finding;

/// What a check hands back.
pub enum Output {
    Finding(Finding),
    /// A count that may not fall (a test file's number of tests): `file|key` → value.
    Floor {
        file: String,
        key: String,
        value: u64,
    },
}

pub trait Check: Sync {
    fn id(&self) -> &'static str;
    fn title(&self) -> &'static str;
    fn description(&self) -> &'static str;
    /// Reads one file at a time, so it can run on only the changed files.
    fn per_file(&self) -> bool;
    /// Refuses settings it does not know: a misspelt setting must not fall back
    /// silently to its default. `exclude` is the engine's and is never passed.
    fn validate(&self, settings: &serde_json::Map<String, serde_json::Value>) -> Result<(), String>;
    fn run(&self, ctx: &Ctx, settings: &serde_json::Map<String, serde_json::Value>) -> Vec<Output>;
}

/// Every check, in run order.
pub fn all() -> &'static [&'static dyn Check] {
    &[&parse::Parse]
}

pub fn by_id(id: &str) -> Option<&'static dyn Check> {
    all().iter().copied().find(|c| c.id() == id)
}
