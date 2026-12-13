//! `test-count` (#18). The commonest way to make a red suite green is to
//! change the suite: delete a test, skip it, loosen it. `escape-hatches`
//! counts skips; this counts what is left. Each test file's number of test
//! definitions is a floor in the baseline: it may rise freely, and a fall —
//! including a deleted file, which falls to 0 — fails until someone records
//! it with `baseline --accept-new`, in a diff a reviewer reads.
//!
//! Counted from the tree, once per definition: a parametrised test is one,
//! and a test quoted in a string or a comment is none.
use super::context::Ctx;
use super::{Check, Output};
use crate::lang::testing::tests_of;

pub struct TestCount;

impl Check for TestCount {
    fn id(&self) -> &'static str {
        "test-count"
    }
    fn title(&self) -> &'static str {
        "Tests are not quietly removed"
    }
    fn description(&self) -> &'static str {
        "Each test file's count of test definitions is a floor: it may rise, and a fall fails until recorded."
    }
    fn reads(&self) -> super::Reads {
        super::Reads::Code(&[super::Need::TESTING])
    }
    fn per_file(&self) -> bool {
        true
    }
    fn by_chunk(&self) -> bool {
        true
    }
    fn validate(&self, settings: &serde_json::Map<String, serde_json::Value>) -> Result<(), String> {
        match settings.keys().next() {
            Some(key) => Err(format!("{key}: unknown setting")),
            None => Ok(()),
        }
    }
    fn settings(&self) -> serde_json::Value {
        serde_json::json!({})
    }
    fn run(&self, ctx: &Ctx, _settings: &serde_json::Map<String, serde_json::Value>) -> Vec<Output> {
        let mut out = Vec::new();
        for file in ctx.files.iter().filter(|f| f.is_test && f.pack.caps.testing.is_some()) {
            let Some(tree) = &file.parsed().tree else { continue };
            let value = tests_of(file.pack, tree, &file.text).len();
            // A helper or fixture with no tests has nothing to lose; no floor for it.
            if value > 0 {
                let value = u64::try_from(value).unwrap_or(u64::MAX);
                out.push(Output::Floor { file: file.rel.clone(), key: "tests".to_owned(), value });
            }
        }
        out
    }
}

#[cfg(test)]
pub(super) mod harness;
#[cfg(test)]
mod tests;
