//! `test-sleeps` (#41). A test that waits a fixed time and then asserts is a
//! race it usually wins: slow on a quiet machine, flaky on a busy one, and the
//! number only ever grows ("150 ms was too short on CI"). Wait for the
//! condition instead — an awaited promise, a settle hook, a selector.
//!
//! A zero-length wait (`asyncio.sleep(0)`, `setTimeout(r, 0)`) yields a turn of
//! the event loop; it is not a sleep. Anywhere in a test file counts: a sleep
//! in a hook delays every test it runs around.
use super::context::Ctx;
use super::finding::{Finding, Severity};
use super::{Check, Output};
use crate::lang::{captures, text_of};

pub struct TestSleeps;

const ID: &str = "test-sleeps";

impl Check for TestSleeps {
    fn id(&self) -> &'static str {
        ID
    }
    fn title(&self) -> &'static str {
        "Tests wait for conditions, not for time"
    }
    fn description(&self) -> &'static str {
        "Fixed sleeps in tests: setTimeout promises, sleep(), waitForTimeout(), time.sleep()."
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
        for file in ctx.files.iter().filter(|f| f.is_test) {
            let Some(cap) = file.pack.caps.testing else { continue };
            let Some(tree) = &file.parsed().tree else { continue };
            for m in captures(file.pack, &file.rel, tree, &file.text, cap.sleeps) {
                let Some(sleep) = m.get("sleep") else { continue };
                // `page.waitForTimeout(900)` is the wait; which page waits is not.
                let from = m.get("from").map_or(sleep.start_byte(), |n| n.start_byte());
                let what = file.text.get(from..sleep.end_byte()).unwrap_or_else(|| text_of(&sleep, &file.text));
                let what = what.split_whitespace().collect::<Vec<_>>().join(" ");
                let line = u32::try_from(sleep.start_position().row.saturating_add(1)).unwrap_or(u32::MAX);
                let message = format!("a fixed sleep ({what}) — wait for the condition it stands in for");
                let f = Finding::new(ID, "fixed-sleep", Severity::Low, &file.rel, line, &what, &message);
                out.push(Output::Finding(f));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests;
