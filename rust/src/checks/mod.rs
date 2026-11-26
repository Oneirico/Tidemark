//! One module per check. A check is a pure function of the files it is given.
pub mod calls;
pub mod complexity;
pub mod config_in_code;
pub mod context;
pub mod cycles;
pub mod dark_tests;
pub mod env;
pub mod error_handling;
pub mod escape_hatches;
pub mod fields;
pub mod finding;
pub mod glob;
pub mod hidden_unicode;
pub mod layers;
pub mod parse;
pub mod size;
pub mod source_pins;
pub mod stubs;
pub mod tag_dispatch;
pub mod test_assertions;
pub mod test_count;
pub mod test_only_code;
pub mod test_sleeps;
pub mod test_tautology;
#[cfg(test)]
mod tests_schema;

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
    /// The JSON Schema of what `validate` accepts, as the `properties` of an
    /// object (`exclude` is the engine's, and not among them). Printed by
    /// `tidemark schema`; `tests_schema` fails when it and `validate` disagree.
    fn settings(&self) -> serde_json::Value;
    fn run(&self, ctx: &Ctx, settings: &serde_json::Map<String, serde_json::Value>) -> Vec<Output>;
}

/// Every check, in run order.
pub fn all() -> &'static [&'static dyn Check] {
    &[
        &parse::Parse,
        &config_in_code::ConfigInCode,
        &env::Env,
        &escape_hatches::EscapeHatches,
        &size::Size,
        &complexity::Complexity,
        &error_handling::ErrorHandling,
        &layers::Layers,
        &calls::Calls,
        &cycles::Cycles,
        &hidden_unicode::HiddenUnicode,
        &test_count::TestCount,
        &test_assertions::TestAssertions,
        &stubs::Stubs,
        &source_pins::SourcePins,
        &dark_tests::DarkTests,
        &test_tautology::TestTautology,
        &test_sleeps::TestSleeps,
        &test_only_code::TestOnlyCode,
        &tag_dispatch::TagDispatch,
    ]
}

pub fn by_id(id: &str) -> Option<&'static dyn Check> {
    all().iter().copied().find(|c| c.id() == id)
}
