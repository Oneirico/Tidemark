//! `doc-claims` (#146). The names a document makes — a path, an npm script, a
//! package, a config key — read and matched as `decision-claims` reads a
//! decision (#91), over the documents people and agents act on. The worst
//! place for a stale name is the file an agent obeys: `AGENTS.md` tells it to
//! run a script, and every session runs the one that is gone.
//!
//! What is read: the Markdown `files` names (by default the agent
//! instruction files and the README) and the specs `documents.specs` names,
//! the whole document. Not read: decision records, whose standing decides
//! what they claim (`decision-claims`); spec changes, which propose names that
//! do not exist yet; generated documents (`documents.homes.generated`); and a
//! changelog, which is history. Of fenced code, only a shell block is read,
//! for its commands (#147), and a Mermaid diagram, for the paths its nodes
//! name (#154).
use serde_json::{Map, Value};

use super::context::{Ctx, DocFile};
use super::decision_claims::commands::is_shell;
use super::decision_claims::manifests::Known;
use super::decision_claims::mermaid::is_mermaid;
use super::decision_claims::{Voice, missing};
use super::documents::Documents;
use super::fields::{Problems, list};
use super::glob::matches_any;
use super::{Check, Output};
use crate::lang::markdown::{Block, Document, Kind};

#[cfg(test)]
mod tests;

pub struct DocClaims;

const ID: &str = "doc-claims";
const FILES: &str = "files";
const KEYS: &str = "keys";
/// The files agents are told to obey, by the names their tools read, at any
/// depth (a glob with no slash matches a basename anywhere).
pub(super) const DEFAULT_FILES: [&str; 11] = [
    "AGENTS.md",
    "**/AGENTS.md",
    "CLAUDE.md",
    "**/CLAUDE.md",
    "GEMINI.md",
    ".claude/skills/**/*.md",
    ".claude/agents/*.md",
    ".claude/commands/**/*.md",
    ".github/copilot-instructions.md",
    ".github/instructions/*.md",
    ".cursor/rules/**/*.md",
];
/// And the README every reader starts from: the root's alone. A README deeper
/// down is often a folder of evidence or a vendored package's.
pub(super) const ROOT_README: &str = "README.md";
const CHANGELOG: [&str; 2] = ["CHANGELOG*.md", "**/CHANGELOG*.md"];

const VOICE: Voice = Voice { id: ID, noun: "document", tail: "correct it, or link it to what replaced it" };

impl Check for DocClaims {
    fn id(&self) -> &'static str {
        ID
    }
    fn title(&self) -> &'static str {
        "What a document names still exists"
    }
    fn description(&self) -> &'static str {
        "A path, npm script, package or config key that an agent instruction file, the README or a spec names, and the tree or its manifests no longer have."
    }
    fn reads(&self) -> super::Reads {
        super::Reads::NoSource
    }
    fn per_file(&self) -> bool {
        false
    }
    fn validate(&self, settings: &Map<String, Value>) -> Result<(), String> {
        let mut problems = Problems::default();
        problems.unknown(settings, &[FILES, KEYS], "");
        problems.strings(settings, FILES, "");
        problems.strings(settings, KEYS, "");
        problems.into_result(())
    }
    fn settings(&self) -> Value {
        serde_json::json!({
            FILES: list("Globs of the Markdown files whose names are checked, in place of the default: the agent instruction files (AGENTS.md, CLAUDE.md, .claude/skills, .github/copilot-instructions.md, …) and the root README.md. Specs in documents.specs are always read."),
            KEYS: list("Globs of JSON config files whose dotted keys (`a.b.c`) a document may name (default none)."),
        })
    }
    fn run(&self, ctx: &Ctx, settings: &Map<String, Value>) -> Vec<Output> {
        let strings = |key: &str| -> Option<Vec<String>> {
            settings.get(key)?.as_array()?.iter().map(|v| v.as_str().map(str::to_owned)).collect()
        };
        let given = strings(FILES);
        let files = given.clone().unwrap_or_else(|| DEFAULT_FILES.map(str::to_owned).to_vec());
        let named = |rel: &str| {
            matches_any(rel, &files) || ctx.documents.is_spec(rel) || (given.is_none() && rel == ROOT_README)
        };
        let read: Vec<&DocFile> =
            ctx.markdown.iter().filter(|d| named(&d.rel) && is_read(ctx.documents, &d.rel)).collect();
        if read.is_empty() {
            return Vec::new();
        }
        let known = Known::read(ctx, &strings(KEYS).unwrap_or_default());
        let found = read.into_iter().flat_map(|file| missing(&VOICE, &file.rel, prose(file.doc()), &known));
        found.map(Output::Finding).collect()
    }
}

/// Named, and neither a decision, a change, generated nor a changelog.
pub(super) fn is_read(docs: &Documents, rel: &str) -> bool {
    let generated = docs.homes.as_ref().is_some_and(|h| matches_any(rel, &h.generated));
    let change = docs.changes.as_ref().is_some_and(|c| c.change_of(rel).is_some());
    let changelog = matches_any(rel, &CHANGELOG.map(str::to_owned));
    !generated && !change && !changelog && !docs.is_decision(rel)
}

/// Every block of prose, with the heading it stands under, if any.
pub(super) fn prose(doc: &Document) -> Vec<(&Block, Option<&Block>)> {
    let mut out = Vec::new();
    let mut under = None;
    for block in &doc.blocks {
        match block.kind {
            Kind::Heading { .. } => under = Some(block),
            Kind::Code { .. } if !is_shell(block) && !is_mermaid(block) => {}
            Kind::Html => {}
            _ => out.push((block, under)),
        }
    }
    out
}
