//! `doc-homes` (#88, `docs/research/agent-slop.md` §5). An agent writes its
//! brief, its plan and its salvaged notes wherever it happens to be, and
//! nothing deletes them; the next agent that globs `*.md` reads them as if
//! they were the repository's. The repository names where Markdown lives,
//! `documents.homes`, and a Markdown file anywhere else is a finding. `tidemark
//! hook write` reads the same list and stops the file being written at all.
//!
//! A closed list, not a list of bad places: a new folder of scratch is caught
//! without anyone having thought of its name. Generated Markdown is declared
//! apart (`generated`) so the list says which files a person should not edit.
use super::context::{Ctx, DocFile};
use super::documents::Homes;
use super::finding::{Finding, Severity};
use super::{Check, Output};

pub struct DocHomes;

pub const ID: &str = "doc-homes";
const RULE: &str = "outside-homes";

/// Why a Markdown file at `path` is not allowed, or None when it is: what the
/// check reports and the write hook says.
pub fn refusal(homes: &Homes, path: &str) -> Option<String> {
    (!homes.allows(path)).then(|| {
        "Markdown outside the repository's homes for documents (documents.homes in .tidemark/config.json) — \
         put it in one of them, fold it into a document there, or delete it"
            .to_owned()
    })
}

impl Check for DocHomes {
    fn id(&self) -> &'static str {
        ID
    }
    fn title(&self) -> &'static str {
        "Markdown lives where the repository says"
    }
    fn description(&self) -> &'static str {
        "Markdown files outside the closed list of globs in documents.homes: agents' briefs, drafts and salvaged notes."
    }
    fn reads(&self) -> super::Reads {
        super::Reads::NoSource
    }
    fn per_file(&self) -> bool {
        true
    }
    fn validate(&self, settings: &serde_json::Map<String, serde_json::Value>) -> Result<(), String> {
        match settings.keys().next() {
            Some(key) => Err(format!("{key}: unknown setting (the homes are documents.homes)")),
            None => Ok(()),
        }
    }
    fn settings(&self) -> serde_json::Value {
        serde_json::json!({})
    }
    fn run(&self, ctx: &Ctx, _settings: &serde_json::Map<String, serde_json::Value>) -> Vec<Output> {
        let Some(homes) = &ctx.documents.homes else { return Vec::new() };
        let finding = |doc: &DocFile| {
            let rel = &doc.rel;
            let message = refusal(homes, rel)?;
            // The file is what was found; there is nothing else in it to name.
            Some(Output::Finding(Finding::new(ID, RULE, Severity::Medium, rel, 1, RULE, &message)))
        };
        ctx.markdown.iter().filter_map(finding).collect()
    }
}

#[cfg(test)]
mod tests;
