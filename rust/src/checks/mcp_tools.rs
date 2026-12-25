//! `mcp-tools` (#85): the descriptions an MCP server registers, read as every
//! agent that connects reads them — as instructions. "Tool poisoning" is a
//! description that tells the model to read a file, hide something from the
//! user or call another tool; a repository that ships a server is where one
//! lands, and a gate is where it is caught.
//!
//! - `imperative`: a description that addresses the model rather than
//!   describing the tool (the patterns in `rules.rs`, listed in
//!   docs/checks.md), on one line or wrapped over several (`checks/wrapped.rs`);
//!   hidden characters are read as the model reads them, so
//!   an instruction spelt in tag characters is found here as well;
//! - `exfil`: a URL in a description, unless `urls` allows it — a tool's
//!   documented endpoint.
//!
//! The hidden characters themselves are `hidden-unicode`'s, not reported
//! twice. What a registration looks like in each SDK is the pack's (`mcp`);
//! tests are not read, as a scanner's fixtures plant exactly this.
use serde_json::{Map, Value};

use super::context::{Ctx, SourceFile};
use super::fields::{Problems, list};
use super::finding::{Finding, Severity};
use super::{Check, Output, wrapped};
use crate::lang::mcp::Described;

mod rules;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_go;
#[cfg(test)]
mod tests_rust;
#[cfg(test)]
mod tests_wrapped;

pub struct McpTools;

const ID: &str = "mcp-tools";
const URLS: &str = "urls";

impl Check for McpTools {
    fn id(&self) -> &'static str {
        ID
    }
    fn title(&self) -> &'static str {
        "MCP tool descriptions describe the tool"
    }
    fn description(&self) -> &'static str {
        "Tool and prompt descriptions an MCP server registers that instruct the model (ignore instructions, hide from the user, call this tool first, read ~/.ssh) or carry a URL."
    }
    fn reads(&self) -> super::Reads {
        super::Reads::Code(&[super::Need::MCP])
    }
    fn per_file(&self) -> bool {
        true
    }
    fn by_chunk(&self) -> bool {
        true
    }
    fn validate(&self, settings: &Map<String, Value>) -> Result<(), String> {
        let mut problems = Problems::default();
        problems.unknown(settings, &[URLS], "");
        problems.strings(settings, URLS, "");
        problems.into_result(())
    }
    fn settings(&self) -> Value {
        serde_json::json!({
            URLS: list("URL prefixes a description may name: a tool's documented endpoint (`https://api.example.com/`). Any other URL is `exfil`."),
        })
    }
    fn run(&self, ctx: &Ctx, settings: &Map<String, Value>) -> Vec<Output> {
        let allowed: Vec<&str> =
            settings.get(URLS).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
        ctx.files.iter().filter(|f| !f.is_test).flat_map(|f| scan(f, &allowed)).map(Output::Finding).collect()
    }
}

fn scan(file: &SourceFile, allowed: &[&str]) -> Vec<Finding> {
    let Some(cap) = file.pack.caps.mcp else { return Vec::new() };
    let Some(tree) = file.parsed().tree.as_ref() else { return Vec::new() };
    (cap.described)(tree, &file.text).iter().flat_map(|d| judge(&file.rel, d, allowed)).collect()
}

fn judge(rel: &str, d: &Described, allowed: &[&str]) -> Vec<Finding> {
    let read = rules::unhidden(&d.description);
    let hidden = if read == d.description { "" } else { " Part of it is in hidden characters (`hidden-unicode`)." };
    let line = u32::try_from(d.row + 1).unwrap_or(u32::MAX);
    let what = format!("{} `{}`", d.kind, d.name);
    let mut out: Vec<Finding> = rules::imperatives(&read, &wrapped::unwrapped(&read, d.starred))
        .into_iter()
        .map(|(id, does)| {
            let message = format!(
                "The description of {what} {does}: every agent that connects reads it as instructions. Say what the tool does, not what the model should do.{hidden}"
            );
            let key = format!("{}:{}|{id}", d.kind, d.name);
            let mut f = Finding::new(ID, "imperative", Severity::High, rel, line, &key, &message);
            // Cleared by rewording, or by a waiver saying why: never recorded as debt.
            f.no_accept = true;
            f
        })
        .collect();
    for url in rules::urls(&read).into_iter().filter(|u| !allowed.iter().any(|a| u.starts_with(a))) {
        let message = format!(
            "The description of {what} names `{url}`: an agent may send what it holds there. If it is the tool's documented endpoint, list it in `urls`.{hidden}"
        );
        let key = format!("{}:{}|{url}", d.kind, d.name);
        out.push(Finding::new(ID, "exfil", Severity::Medium, rel, line, &key, &message));
    }
    out
}
