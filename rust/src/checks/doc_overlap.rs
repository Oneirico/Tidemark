//! `doc-overlap` (#89, `docs/research/agent-slop.md` §5): documents that
//! restate each other, fenced code copied from a source file, and documents
//! nothing links to. Two copies of one text drift apart, and an agent reads
//! the wrong one; a copied block drifts from the code it shows.
//!
//! Overlap is 8-word shingle containment: the share of the smaller document's
//! phrases the other holds. Each pair at or past `containment` is one finding
//! on the smaller document, keyed by the other, so the baseline ratchets the
//! number of pairs. Generated copies are declared in `mirrors`, a list that may
//! only shrink: its length is a measure the baseline keeps. A template's
//! phrases are not counted anywhere, so documents written from it pass.
//!
//! Every Markdown file is read, whatever the global `exclude` says (ADR-0003
//! §7.2); `ignore` leaves some out entirely, and so does `documents`: an
//! archived change is history, which restates the specs it was folded into
//! by design. A live change's delta restates the requirements it modifies, so
//! a delta is not compared with a spec or another delta (`spec-folding` reads
//! them). Specs and a live change's files are read by path by the tooling that
//! keeps them, so they need no inbound link. Orphans are report-only: a check
//! has no history, so it cannot tell a forgotten document from a new one.
use crate::checks::context::{Ctx, DocFile};
use crate::checks::documents::Documents;
use crate::checks::finding::{Finding, Severity};
use crate::checks::glob::matches_any;
use crate::checks::shingles::{self, Index, Shingles};
use crate::checks::{Check, Output};
use crate::lang::markdown::{Document, Kind};

mod code;
mod orphans;
mod settings;
#[cfg(test)]
mod tests;

use settings::{Mirror, Settings};

pub struct DocOverlap;

const ID: &str = "doc-overlap";

/// Where a finding about the settings is filed.
const CONFIG: &str = ".tidemark/config.json";

impl Check for DocOverlap {
    fn id(&self) -> &'static str {
        ID
    }
    fn title(&self) -> &'static str {
        "Documents say a thing once"
    }
    fn description(&self) -> &'static str {
        "Documents that restate each other, fenced code copied from a source file, and documents nothing links to."
    }
    fn reads(&self) -> super::Reads {
        super::Reads::NoSource
    }
    fn per_file(&self) -> bool {
        false
    }
    fn validate(&self, settings: &serde_json::Map<String, serde_json::Value>) -> Result<(), String> {
        Settings::read(settings).map(|_| ())
    }
    fn settings(&self) -> serde_json::Value {
        Settings::schema()
    }
    fn run(&self, ctx: &Ctx, settings: &serde_json::Map<String, serde_json::Value>) -> Vec<Output> {
        let Ok(settings) = Settings::read(settings) else { return Vec::new() };
        let docs = read(ctx.markdown, &settings, ctx.documents);
        let mut used = vec![false; settings.mirrors.len()];
        let mut found = restated(&docs, &settings, &mut used);
        found.extend(code::copied(ctx, &docs, &settings.mirrors, &mut used));
        found.extend(orphans::orphans(&docs, &settings, ctx.ages));
        found.extend(mirror_findings(&settings.mirrors, &used));
        found.into_iter().map(Output::Finding).collect()
    }
}

/// One Markdown file the check reads.
pub(super) struct Doc<'a> {
    pub rel: &'a str,
    pub doc: &'a Document,
    pub template: bool,
    /// What `documents` says it is: a spec, and a live change's delta.
    pub spec: bool,
    pub delta: bool,
    /// Read by path: a spec, or any file of a live change.
    pub reached: bool,
    /// The prose's words, code left out.
    pub words: usize,
    /// The prose's shingles, a template's left out.
    pub shingles: Shingles,
}

/// Every Markdown file `ignore` leaves in, but an archived change, read, with
/// its shingles.
fn read<'a>(markdown: &'a [DocFile], settings: &Settings, documents: &Documents) -> Vec<Doc<'a>> {
    let changes = documents.changes.as_ref();
    let mut docs: Vec<Doc> = markdown
        .iter()
        .filter(|m| !matches_any(&m.rel, &settings.ignore))
        .filter_map(|m| {
            let change = changes.and_then(|c| Some((c, c.change_of(&m.rel)?)));
            if change.as_ref().is_some_and(|(_, change)| change.archived) {
                return None;
            }
            let delta = change.as_ref().is_some_and(|(c, change)| c.is_delta(change, &m.rel));
            let spec = documents.is_spec(&m.rel);
            let doc = m.doc();
            let words = shingles::words(&prose(doc));
            Some(Doc {
                rel: &m.rel,
                template: matches_any(&m.rel, &settings.templates),
                spec,
                delta,
                reached: spec || change.is_some(),
                words: words.len(),
                shingles: shingles::shingles(&words),
                doc,
            })
        })
        .collect();
    let boilerplate: Shingles = docs.iter().filter(|d| d.template).flat_map(|d| d.shingles.iter().copied()).collect();
    if !boilerplate.is_empty() {
        for d in docs.iter_mut().filter(|d| !d.template) {
            d.shingles.retain(|h| !boilerplate.contains(h));
        }
    }
    docs
}

/// What a reader reads as text: headings, paragraphs, items and quotes.
fn prose(doc: &Document) -> String {
    let prose = doc
        .blocks
        .iter()
        .filter(|b| matches!(b.kind, Kind::Heading { .. } | Kind::Paragraph | Kind::Item { .. } | Kind::Quote));
    prose.map(|b| b.plain.as_str()).collect::<Vec<_>>().join("\n")
}

/// Whether a mirror declares `a` and `b` a source and its copy, either way
/// round; the first that does is marked used.
pub(super) fn mirrored(list: &[Mirror], used: &mut [bool], a: &str, b: &str) -> bool {
    let declares = |m: &Mirror| {
        let (source, copy) = (std::slice::from_ref(&m.source), std::slice::from_ref(&m.copy));
        (matches_any(a, source) && matches_any(b, copy)) || (matches_any(b, source) && matches_any(a, copy))
    };
    let Some(i) = list.iter().position(declares) else { return false };
    if let Some(u) = used.get_mut(i) {
        *u = true;
    }
    true
}

/// Each pair of documents at or past `containment`, filed on the smaller one.
fn restated(docs: &[Doc], settings: &Settings, used: &mut [bool]) -> Vec<Finding> {
    let compared: Vec<&Doc> = docs.iter().filter(|d| !d.template && d.words >= settings.min_words).collect();
    let sets: Vec<Shingles> = compared.iter().map(|d| d.shingles.clone()).collect();
    let mut out = Vec::new();
    for ((a, b), shared) in Index::new(&sets).pairs() {
        let (Some(da), Some(db)) = (compared.get(a), compared.get(b)) else { continue };
        let share = shingles::containment(shared, da.shingles.len(), db.shingles.len());
        let by_design = |x: &Doc, y: &Doc| x.delta && (y.delta || y.spec);
        if share < settings.containment || by_design(da, db) || by_design(db, da) {
            continue;
        }
        if mirrored(&settings.mirrors, used, da.rel, db.rel) {
            continue;
        }
        // The smaller is the one held; of two the same size, the later path,
        // which is more often the copy.
        let later = |x: &Doc, y: &Doc| {
            (x.shingles.len(), std::cmp::Reverse(x.rel)) < (y.shingles.len(), std::cmp::Reverse(y.rel))
        };
        let (held, holder) = if later(db, da) { (db, da) } else { (da, db) };
        let pct = (share * 100.0).round();
        let message = format!(
            "{pct}% of this document's 8-word phrases are also in {}: two copies drift apart. Keep one and link to it, or declare a generated copy in `mirrors`.",
            holder.rel
        );
        let key = format!("restates {}", holder.rel);
        out.push(Finding::new(ID, "restated", Severity::Medium, held.rel, 1, &key, &message));
    }
    out
}

/// The mirror list's length, which the baseline keeps so the list may only
/// shrink, and each mirror that no longer copies anything.
fn mirror_findings(list: &[Mirror], used: &[bool]) -> Vec<Finding> {
    if list.is_empty() {
        return Vec::new();
    }
    let n = list.len();
    let message =
        format!("{n} declared mirror(s): generated copies the check does not report. The list may only shrink.");
    let mut count = Finding::new(ID, "mirrors", Severity::Low, CONFIG, 0, "declared", &message);
    count.measure = u64::try_from(n).ok();
    let mut out = vec![count];
    for (m, used) in list.iter().zip(used) {
        if *used {
            continue;
        }
        let key = format!("{} -> {}", m.source, m.copy);
        let message = format!("the mirror {key} copies nothing any more: remove it from `mirrors`.");
        let mut stale = Finding::new(ID, "stale-mirror", Severity::Low, CONFIG, 0, &key, &message);
        stale.advisory = true;
        out.push(stale);
    }
    out
}
