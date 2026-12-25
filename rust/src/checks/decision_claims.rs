//! `decision-claims` (#91). A decision record names paths, scripts, packages
//! and config keys; when they go, the record is wrong and nothing says so.
//! Most of 3,000+ projects had at least one outdated code reference in their
//! documentation (Tan, Wagner, Treude; `docs/research/agent-slop.md` §4).
//!
//! What counts, and what does not:
//!   - only the *Decision* section of a record whose status is accepted, or
//!     that has no status field: the options it rejected are named because
//!     they are not used, a proposal's names may not exist yet, and a
//!     superseded, rejected or deprecated record is history;
//!   - only what the syntax says is a name (`claims`): a bare word in
//!     backticks could be anything;
//!   - a name is matched against the whole tree, excluded files included,
//!     and against every manifest in it, generously: a path written from
//!     inside a folder (`src/a.rs` for `rust/src/a.rs`) is found;
//!   - a name in a paragraph, item or section that says it is removed
//!     passes: it is gone because the decision held;
//!   - a renamed name that the record links to what replaced it, in the
//!     same paragraph or item, passes: the record says where it went.
use std::collections::BTreeSet;

use serde_json::{Map, Value};

use super::context::Ctx;
use super::documents::{Decisions, Status};
use super::fields::{Problems, list};
use super::finding::{Finding, Severity};
use super::{Check, Output, wrapped};
use crate::lang::markdown::{Block, Document, Kind};
use claims::{Claim, What};
use manifests::Known;

pub(super) mod claims;
pub(super) mod manifests;
pub(super) use claims::{commands, mermaid};
#[cfg(test)]
mod tests;

pub struct DecisionClaims;

const ID: &str = "decision-claims";
const SECTIONS: &str = "sections";
/// Nygard's heading, and MADR's.
const DEFAULT_SECTIONS: [&str; 2] = ["Decision", "Decision outcome"];
const KEYS: &str = "keys";
/// How far after a missing name, in the block's text, a link to its new name may stand.
const RENAME_REACH: usize = 160;

impl Check for DecisionClaims {
    fn id(&self) -> &'static str {
        ID
    }
    fn title(&self) -> &'static str {
        "What a decision names still exists"
    }
    fn description(&self) -> &'static str {
        "A path, npm script, package or config key that an accepted decision record's Decision section names, and the tree or its manifests no longer have."
    }
    fn reads(&self) -> super::Reads {
        super::Reads::NoSource
    }
    fn per_file(&self) -> bool {
        false
    }
    fn validate(&self, settings: &Map<String, Value>) -> Result<(), String> {
        let mut problems = Problems::default();
        problems.unknown(settings, &[SECTIONS, KEYS], "");
        problems.strings(settings, SECTIONS, "");
        problems.strings(settings, KEYS, "");
        problems.into_result(())
    }
    fn settings(&self) -> Value {
        serde_json::json!({
            SECTIONS: list("Headings whose section is the decision, ignoring case and a leading number (default \"Decision\", \"Decision outcome\")."),
            KEYS: list("Globs of JSON config files whose dotted keys (`a.b.c`) a decision may name (default none)."),
        })
    }
    fn run(&self, ctx: &Ctx, settings: &Map<String, Value>) -> Vec<Output> {
        let Some(decisions) = ctx.documents.decisions.as_ref() else { return Vec::new() };
        let strings = |key: &str| -> Option<Vec<String>> {
            settings.get(key)?.as_array()?.iter().map(|v| v.as_str().map(str::to_owned)).collect()
        };
        let sections = strings(SECTIONS).unwrap_or_else(|| DEFAULT_SECTIONS.map(str::to_owned).to_vec());
        let known = Known::read(ctx, &strings(KEYS).unwrap_or_default());
        let mut out = Vec::new();
        for file in ctx.markdown.iter().filter(|d| ctx.documents.is_decision(&d.rel)) {
            let doc = file.doc();
            if standing(doc, decisions) {
                out.extend(record(&file.rel, doc, &sections, &known));
            }
        }
        out.into_iter().map(Output::Finding).collect()
    }
}

/// Accepted, or with no status at all: a record that still says what is.
fn standing(doc: &Document, decisions: &Decisions) -> bool {
    match doc.field(&decisions.status_field) {
        None => true,
        Some(field) => decisions.status_of(&field.value) == Some(Status::Accepted),
    }
}

/// The blocks under a heading `sections` names, nested headings included,
/// each with the heading it stands under.
fn decision_blocks<'d>(doc: &'d Document, sections: &[String]) -> Vec<(&'d Block, &'d Block)> {
    let mut out = Vec::new();
    let mut under = None;
    for block in decision_range(doc, sections).into_iter().filter_map(|i| doc.blocks.get(i)) {
        match block.kind {
            Kind::Heading { .. } => under = Some(block),
            Kind::Code { .. } if !commands::is_shell(block) && !mermaid::is_mermaid(block) => {}
            Kind::Html => {}
            _ => out.extend(under.map(|heading| (block, heading))),
        }
    }
    out
}

/// The indices of the blocks in the decision's sections, their headings included.
fn decision_range(doc: &Document, sections: &[String]) -> BTreeSet<usize> {
    let named = |block: &Block| {
        let title = block.plain.trim_start_matches(|c: char| c.is_ascii_digit() || ".§ ".contains(c));
        let title = title.trim().trim_end_matches(':');
        sections.iter().any(|s| s.eq_ignore_ascii_case(title))
    };
    let named_at = |i: usize| doc.blocks.get(i).is_some_and(named);
    doc.sections().into_iter().filter(|s| named_at(s.heading)).flat_map(|s| s.heading..s.end).collect()
}

/// Words that say a name is being taken away: a decision that removes a
/// script names it, and it is gone because the decision held.
const REMOVING: [&str; 6] = ["remov", "delet", "retir", "drop", "obsolet", "gone"];

/// Read from the prose, not the names in it: `src/gone.ts` is not a removal.
pub(super) fn removes(block: &Block) -> bool {
    let plain = block.code.iter().fold(block.plain.to_lowercase(), |p, c| p.replace(&c.text.to_lowercase(), " "));
    plain.split(|c: char| !c.is_alphanumeric()).any(|word| REMOVING.iter().any(|r| word.starts_with(r)))
}

/// Who is speaking in a finding's message, and what it asks for.
pub(super) struct Voice {
    pub id: &'static str,
    pub noun: &'static str,
    pub tail: &'static str,
}

const VOICE: Voice = Voice { id: ID, noun: "decision", tail: "link it to what replaced it, or supersede the decision" };

/// One finding per name a record's decision makes and the repository lacks.
fn record(rel: &str, doc: &Document, sections: &[String], known: &Known) -> Vec<Finding> {
    let blocks = decision_blocks(doc, sections).into_iter().map(|(block, heading)| (block, Some(heading)));
    missing(&VOICE, rel, blocks, known)
}

/// One finding per name the blocks make and the repository lacks, each block
/// with the heading it stands under: a block or heading that says a name is
/// removed passes, and so does a name linked to its replacement.
pub(super) fn missing<'d>(
    voice: &Voice,
    rel: &str,
    blocks: impl IntoIterator<Item = (&'d Block, Option<&'d Block>)>,
    known: &Known,
) -> Vec<Finding> {
    let dir = rel.rsplit_once('/').map_or("", |(dir, _)| dir);
    let mut keys = BTreeSet::new();
    let mut out = Vec::new();
    for (block, heading) in blocks {
        if removes(block) || heading.is_some_and(removes) {
            continue;
        }
        let claims: Vec<Claim> = claims::of(block, dir).into_iter().filter(|c| is_claim(c, known)).collect();
        let found: Vec<usize> = claims.iter().filter(|c| link_found(c, known)).map(|c| c.at).collect();
        // A link that leads nowhere is `doc-links`' (#148); here a link only shows a rename.
        let judged = claims.iter().filter(|c| !matches!(c.what, What::Link { .. }));
        for claim in judged.filter(|c| !exists(c, known) && !disowned(block, c)) {
            let renamed = found.iter().any(|at| *at > claim.at && *at <= claim.at + claim.name.len() + RENAME_REACH);
            let (rule, message) = described(voice, claim);
            let key = format!("{rule}:{}", claim.name);
            if !renamed && keys.insert(key.clone()) {
                out.push(Finding::new(voice.id, rule, Severity::Low, rel, claim.line, &key, &message));
            }
        }
    }
    out
}

/// Words that, just before a name, say it is not this tree's: "no `modules/`"
/// is absent on purpose; "every product's `docs/kb/`" is another repository's.
const NOT_HERE: [&str; 4] = ["no", "not", "without", "never"];

/// The words before a name in its block, a paragraph's line break as the space
/// it is: "there is no", then the name on the next line. From two lines above,
/// which is further than any word asked for is.
pub(super) fn before(block: &Block, claim: &Claim) -> String {
    let (above, after) = block.text.split_at_checked(claim.at).unwrap_or_default();
    let start = above.rmatch_indices('\n').nth(2).map_or(0, |(i, _)| i + 1);
    let end = claim.at + after.find('\n').unwrap_or(after.len());
    let mut text = wrapped::flowed(block.text.get(start..end).unwrap_or_default());
    text.truncate(claim.at - start);
    text
}

pub(super) fn disowned(block: &Block, claim: &Claim) -> bool {
    let before = before(block, claim);
    let before = before.trim_end_matches(['`', '[', ' ']);
    let word = before.rsplit(|c: char| c.is_whitespace() || c == '(').next().unwrap_or_default().to_lowercase();
    NOT_HERE.contains(&word.as_str()) || word.ends_with("'s") || word.ends_with("’s")
}

/// A code span's path names something only when its first segment is in
/// the tree; a dotted name is a key only when it starts at a config file's
/// top level. `and/or` and `serde.Serialize` are not claims.
fn is_claim(claim: &Claim, known: &Known) -> bool {
    match &claim.what {
        What::Path { candidates } => candidates.iter().any(|(_, first)| known.paths.contains(first)),
        What::Key => known.names_a_key(&claim.name),
        What::Link { .. } | What::Script | What::Package(_) => true,
        What::Target | What::Recipe | What::Binary | What::Invoked { .. } => true,
    }
}

fn link_found(claim: &Claim, known: &Known) -> bool {
    matches!(&claim.what, What::Link { target } if known.paths.contains(target))
}

fn exists(claim: &Claim, known: &Known) -> bool {
    match &claim.what {
        What::Path { candidates } => {
            candidates.iter().any(|(path, _)| known.tails.contains(path) || known.unlisted(path))
        }
        What::Link { target } => known.paths.contains(target) || known.unlisted(target),
        What::Script => known.scripts.contains(&claim.name),
        What::Package(registry) => known.has_package(*registry, &claim.name),
        What::Key => known.has_key(&claim.name),
        What::Target => known.has_target(&claim.name),
        What::Recipe => known.has_recipe(&claim.name),
        What::Binary => known.has_binary(&claim.name),
        What::Invoked { candidates } => candidates.iter().any(|(path, _)| known.paths.contains(path)),
    }
}

fn described(voice: &Voice, claim: &Claim) -> (&'static str, String) {
    let (name, noun, tail) = (&claim.name, voice.noun, voice.tail);
    match &claim.what {
        What::Path { .. } | What::Link { .. } | What::Invoked { .. } => {
            ("missing-path", format!("The {noun} names `{name}`, which is not in the tree: {tail}."))
        }
        What::Script => {
            ("missing-script", format!("The {noun} names the script `{name}`, which no package.json has: {tail}."))
        }
        What::Package(registry) => (
            "missing-package",
            format!("The {noun} names the {} package `{name}`, which no manifest declares: {tail}.", registry.as_str()),
        ),
        What::Key => ("missing-key", format!("The {noun} names the key `{name}`, which no config file has: {tail}.")),
        What::Target => ("missing-target", format!("The {noun} runs `make {name}`, which no Makefile has: {tail}.")),
        What::Recipe => ("missing-recipe", format!("The {noun} runs `just {name}`, which no justfile has: {tail}.")),
        What::Binary => {
            ("missing-binary", format!("The {noun} runs the binary `{name}`, which no crate builds: {tail}."))
        }
    }
}
