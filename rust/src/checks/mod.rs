//! One module per check. A check is a pure function of the files it is given.
pub mod agent_config;
pub mod agent_instructions;
pub mod calls;
pub mod comment_narration;
pub mod complexity;
pub mod config_in_code;
pub mod context;
pub mod custom_properties;
pub mod cycles;
pub mod dark_tests;
pub mod dead_policy;
pub mod decision_claims;
pub mod decision_records;
pub mod deferred_imports;
pub mod dependencies;
pub mod doc_claims;
pub mod doc_drift;
pub mod doc_homes;
pub mod doc_links;
pub mod doc_overlap;
pub mod documents;
pub mod duplication;
pub mod env;
pub mod error_handling;
pub mod error_reporting;
pub mod escape_hatches;
pub mod fields;
pub mod finding;
pub mod flags;
pub mod glob;
pub mod hidden_unicode;
pub mod http_api;
pub mod instructions;
pub mod layers;
pub mod lfs;
pub mod literals;
pub mod machine_written;
pub mod manifests;
pub mod mcp_tools;
pub mod pairs;
pub mod parallel;
pub mod parse;
pub mod property_runs;
pub mod reading;
pub mod requirement_ids;
pub mod shapes;
pub mod shingles;
pub mod single_implementation;
pub mod size;
pub mod source_pins;
pub mod spec_folding;
pub mod stubs;
pub mod style_literals;
pub mod tag_dispatch;
pub mod test_assertions;
pub mod test_count;
pub mod test_mirror;
pub mod test_mocks;
pub mod test_only_code;
pub mod test_sleeps;
pub mod test_tautology;
#[cfg(test)]
mod tests_bash;
#[cfg(test)]
mod tests_go;
#[cfg(test)]
mod tests_go_gates;
#[cfg(test)]
mod tests_go_records;
#[cfg(test)]
mod tests_go_testing;
#[cfg(test)]
mod tests_rust_testing;
#[cfg(test)]
mod tests_schema;
pub mod versions;
mod wrapped;

use context::Ctx;
use finding::Finding;

pub use crate::lang::caps::Need;

/// Which languages a check reads (#89).
#[derive(Clone, Copy)]
pub enum Reads {
    /// Source files, in every language whose pack has all of these: a file in
    /// another language is skipped. Empty: every language.
    Code(&'static [Need]),
    /// No source file through a pack: Markdown, manifests, the tree.
    NoSource,
}

/// What a check hands back.
pub enum Output {
    Finding(Finding),
    /// A count that may not fall (a test file's number of tests): `file|key` → value.
    Floor {
        file: String,
        key: String,
        value: u64,
    },
    /// What one function measures, over a limit or not: read by the health
    /// score (#59), never a finding, never baselined, waived or gating.
    Measured {
        file: String,
        /// The function's name, as its findings are keyed.
        key: String,
        /// The class, `impl` or receiver the function is a method of: beside
        /// the key, never in it (#69).
        owner: Option<String>,
        /// 1-based; for navigation only.
        line: u32,
        measures: Measures,
    },
    /// A function that is one side of a copy `duplication` reports, and the
    /// share of the smaller body the pair holds in common: read by the health
    /// score (#95) beside the `Measured` of the same function, never a finding.
    Copied {
        file: String,
        /// The function's name, as `Measured` keys it.
        key: String,
        /// 1-based, as `Measured` gives it: two functions of one name in a
        /// file are told apart by it within one run, never across runs.
        line: u32,
        /// In percent.
        share: u64,
    },
}

/// A function's measures, as `complexity` takes them and the health score reads them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Measures {
    /// 1 + decision points.
    pub complexity: u64,
    /// The deepest control block.
    pub nesting: u64,
    /// Outermost control blocks that nest `bumpDepth` deep.
    pub bumps: u64,
    pub params: u64,
    /// Boolean operators in the worst `if`/`while` condition; 0 with none.
    pub condition_operators: u64,
    /// Code lines, nested functions' included.
    pub lines: u64,
    /// The share, in percent, of a copy `duplication` reports that this
    /// function is a side of; the largest when it is in more than one, 0 in
    /// none. Not `complexity`'s: the engine fills it in from `Copied` (#95).
    pub duplicated: u64,
}

pub trait Check: Sync {
    fn id(&self) -> &'static str;
    fn title(&self) -> &'static str;
    fn description(&self) -> &'static str;
    /// Which languages it reads, declared rather than found by running it:
    /// `tidemark languages` prints the table, and `report` names the languages
    /// present that a check skipped. Declare every capability `run` gives up
    /// on a file without; `tests_languages` holds this to the source.
    fn reads(&self) -> Reads;
    /// Whether it reads `Ctx::stylesheets`, which no pack does (#141).
    fn stylesheets(&self) -> bool {
        false
    }
    /// Reads one file at a time, so it can run on only the changed files.
    fn per_file(&self) -> bool;
    /// Its output over files `a` then `b` is its output over `a` followed by
    /// its output over `b`, and it reads nothing of `Ctx` but `files`,
    /// `stylesheets` (after `files`), `own_domains` and `properties` (the same
    /// for every chunk): nothing carried from one file to the next, nothing
    /// from `others`. The engine may then run it on chunks of the files at once
    /// (#77). Off unless a check says so: a wrong yes changes the output.
    fn by_chunk(&self) -> bool {
        false
    }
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
        &style_literals::StyleLiterals,
        &size::Size,
        &complexity::Complexity,
        &error_handling::ErrorHandling,
        &layers::Layers,
        &calls::Calls,
        &cycles::Cycles,
        &deferred_imports::DeferredImports,
        &dependencies::Dependencies,
        &hidden_unicode::HiddenUnicode,
        &agent_config::AgentConfig,
        &agent_instructions::AgentInstructions,
        &mcp_tools::McpTools,
        &http_api::HttpApi,
        &test_count::TestCount,
        &test_assertions::TestAssertions,
        &test_mocks::TestMocks,
        &stubs::Stubs,
        &comment_narration::CommentNarration,
        &source_pins::SourcePins,
        &dark_tests::DarkTests,
        &test_tautology::TestTautology,
        &test_mirror::TestMirror,
        &test_sleeps::TestSleeps,
        &property_runs::PropertyRuns,
        &test_only_code::TestOnlyCode,
        &tag_dispatch::TagDispatch,
        &single_implementation::SingleImplementation,
        &literals::Literals,
        &duplication::Duplication,
        &shapes::Shapes,
        &decision_records::DecisionRecords,
        &doc_homes::DocHomes,
        &doc_overlap::DocOverlap,
        &spec_folding::SpecFolding,
        &decision_claims::DecisionClaims,
        &doc_claims::DocClaims,
        &doc_links::DocLinks,
        &doc_drift::DocDrift,
        &requirement_ids::RequirementIds,
        &dead_policy::DeadPolicy,
        &versions::Versions,
        &error_reporting::ErrorReporting,
        &flags::Flags,
        &pairs::Pairs,
    ]
}

pub fn by_id(id: &str) -> Option<&'static dyn Check> {
    all().iter().copied().find(|c| c.id() == id)
}
