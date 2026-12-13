//! `decision-records` (#87): decision records whose status has drifted from
//! what they say (`docs/research/agent-slop.md` §4). Over the files
//! `documents.decisions` names, read by the Markdown reader:
//!
//!   status-body  the body opens a sentence with "Superseded by …" (a word of
//!                the superseded class, then `by`, then a record) and the status is Proposed
//!                or Accepted; a status the record's words do not know, such
//!                as `Partially superseded by ADR-9` where only `Superseded`
//!                is the class's, is left alone;
//!   one-way      it supersedes, or is superseded by, a record that names it
//!                nowhere: a link, a path, a number;
//!   number       two records share the number `documents.decisions.number` reads;
//!   size         a record over `maxBytes` (default 40,000), measured;
//!   amendments   more than `maxAmendments` (default 3) headings or fields
//!                that `amendment` matches, measured.
//!
//! What git knows — Proposed for more than `proposedDays`, `acceptedAtOnce`
//! records accepted in one commit — the CLI reports with `--base`, never
//! gating: a check reads no history.
use std::collections::BTreeMap;

use serde_json::{Map, Value};

use super::context::{Ctx, DocFile};
use super::documents::{Decisions, Status};
use super::fields::{Problems, integer};
use super::finding::{Finding, Severity};
use super::{Check, Output};
use crate::lang::markdown::Document;

mod claims;
mod enforcement;

use claims::{Claim, Index, claims, named, prefixes};

pub struct DecisionRecords;

pub const ID: &str = "decision-records";
const MAX_BYTES: (&str, u64) = ("maxBytes", 40_000);
const MAX_AMENDMENTS: (&str, u64) = ("maxAmendments", 3);
const PROPOSED_DAYS: (&str, u64) = ("proposedDays", 30);
const ACCEPTED_AT_ONCE: (&str, u64) = ("acceptedAtOnce", 5);
const AMENDMENT: (&str, &str) = ("amendment", r"(?i)^(§?[\d.]+\s+)?amend");
const LIMITS: [(&str, u64); 4] = [MAX_BYTES, MAX_AMENDMENTS, PROPOSED_DAYS, ACCEPTED_AT_ONCE];

impl Check for DecisionRecords {
    fn id(&self) -> &'static str {
        ID
    }
    fn title(&self) -> &'static str {
        "Decision records say what their status says"
    }
    fn description(&self) -> &'static str {
        "Decision records whose body says they are superseded while the status says otherwise, supersede links that point one way, duplicate numbers, and records over a size or amendment budget."
    }
    fn reads(&self) -> super::Reads {
        super::Reads::NoSource
    }
    fn per_file(&self) -> bool {
        false
    }
    fn validate(&self, settings: &Map<String, Value>) -> Result<(), String> {
        let mut problems = Problems::default();
        let known: Vec<&str> = LIMITS
            .iter()
            .map(|(k, _)| *k)
            .chain([AMENDMENT.0, enforcement::UNENFORCED, enforcement::EXEMPT_FIELD.0])
            .collect();
        problems.unknown(settings, &known, "");
        if settings.get(enforcement::UNENFORCED).is_some_and(|v| !v.is_boolean()) {
            problems.add(enforcement::UNENFORCED, "must be true or false");
        }
        problems.string(settings, enforcement::EXEMPT_FIELD.0, "");
        for (key, _) in LIMITS {
            if settings.get(key).is_some_and(|v| !v.as_u64().is_some_and(|n| n >= 1)) {
                problems.add(key, "must be an integer of at least 1");
            }
        }
        if let Some(pattern) = problems.string(settings, AMENDMENT.0, "") {
            problems.regex(&pattern, AMENDMENT.0);
        }
        problems.into_result(())
    }
    fn settings(&self) -> Value {
        let pattern = serde_json::json!({
            "type": "string",
            "description": format!("A pattern over a heading's text or a field's key that marks an amendment (default `{}`).", AMENDMENT.1),
        });
        serde_json::json!({
            (MAX_BYTES.0): integer(1, &format!("Bytes a record may have (default {}).", MAX_BYTES.1)),
            (MAX_AMENDMENTS.0): integer(1, &format!("Amendments a record may have (default {}).", MAX_AMENDMENTS.1)),
            (PROPOSED_DAYS.0): integer(1, &format!("With `--base`: days a record may stay Proposed before it is reported (default {}).", PROPOSED_DAYS.1)),
            (ACCEPTED_AT_ONCE.0): integer(1, &format!("With `--base`: records one commit may accept before it is reported (default {}).", ACCEPTED_AT_ONCE.1)),
            (AMENDMENT.0): pattern,
            (enforcement::UNENFORCED): { "type": "boolean", "description": "Report, never gating, each accepted record that no `layers` or `calls` rule names in its `decision` (default false)." },
            (enforcement::EXEMPT_FIELD.0): { "type": "string", "description": format!("The field a record says it needs no rule in, with a value starting \"no\" (default `{}`).", enforcement::EXEMPT_FIELD.1) },
        })
    }
    fn run(&self, ctx: &Ctx, settings: &Map<String, Value>) -> Vec<Output> {
        let Some(decisions) = ctx.documents.decisions.as_ref() else { return Vec::new() };
        let records: Vec<&DocFile> = ctx.markdown.iter().filter(|d| ctx.documents.is_decision(&d.rel)).collect();
        let mut out = numbers_shared(&records, decisions);
        out.extend(drift(&records, decisions));
        out.extend(budgets(&records, settings));
        out.extend(enforcement::findings(ctx, &records, decisions, settings));
        out.into_iter().map(Output::Finding).collect()
    }
}

/// A validated limit, or its default; the CLI reads the git half's with it.
pub fn limit(settings: &Map<String, Value>, (name, default): (&str, u64)) -> u64 {
    settings.get(name).and_then(Value::as_u64).unwrap_or(default)
}

/// `proposedDays` and `acceptedAtOnce`, for the CLI.
pub fn git_limits(settings: &Map<String, Value>) -> (u64, u64) {
    (limit(settings, PROPOSED_DAYS), limit(settings, ACCEPTED_AT_ONCE))
}

/// A record's status: its class, and the value as written.
pub fn status_of(doc: &Document, decisions: &Decisions) -> Option<(Status, String, u32)> {
    let field = doc.field(&decisions.status_field)?;
    Some((decisions.status_of(&field.value)?, field.value, field.line))
}

/// Each record's number, by what `number` reads from its file name.
fn numbers(records: &[&DocFile], decisions: &Decisions) -> BTreeMap<u64, Vec<String>> {
    let Some(re) = decisions.number.as_deref().and_then(|p| regex::Regex::new(p).ok()) else { return BTreeMap::new() };
    let mut out: BTreeMap<u64, Vec<String>> = BTreeMap::new();
    for record in records {
        let name = record.rel.rsplit('/').next().unwrap_or_default();
        let n = re.captures(name).and_then(|c| c.get(1)).and_then(|m| m.as_str().parse::<u64>().ok());
        if let Some(n) = n {
            out.entry(n).or_default().push(record.rel.clone());
        }
    }
    out
}

fn numbers_shared(records: &[&DocFile], decisions: &Decisions) -> Vec<Finding> {
    let mut out = Vec::new();
    for (n, files) in numbers(records, decisions).iter().filter(|(_, f)| f.len() > 1) {
        for file in files {
            let others: Vec<&str> = files.iter().filter(|f| *f != file).map(String::as_str).collect();
            let message = format!("number {n} is also {}", others.join(", "));
            out.push(Finding::new(ID, "number", Severity::Medium, file, 0, &n.to_string(), &message));
        }
    }
    out
}

/// `status-body` and `one-way`, from what each record claims.
fn drift(records: &[&DocFile], decisions: &Decisions) -> Vec<Finding> {
    let numbers = numbers(records, decisions);
    let paths: Vec<&str> = records.iter().map(|r| r.rel.as_str()).collect();
    let prefixes = prefixes(&paths);
    let index = Index { paths: &paths, numbers: &numbers, prefixes: &prefixes };
    let names: BTreeMap<&str, Vec<String>> =
        records.iter().map(|r| (r.rel.as_str(), named(r.doc(), &r.rel, &index))).collect();
    let mut out = Vec::new();
    for record in records {
        let said = claims(record.doc(), &record.rel, decisions, &index);
        let status = status_of(record.doc(), decisions);
        // A record no longer in force misleads no one by saying so twice.
        let live = status.as_ref().filter(|(s, _, _)| matches!(s, Status::Proposed | Status::Accepted));
        // A banner names its successor; "superseded by `apply_edits`" is about code.
        let banner = said.iter().find(|s| s.claim == Claim::SupersededBy && !s.names.is_empty());
        if let (Some((status, _, _)), Some(banner)) = (live, banner) {
            let message = format!("the status is {} but it says \"{}\"", status.as_str(), banner.text);
            out.push(Finding::new(
                ID,
                "status-body",
                Severity::Medium,
                &record.rel,
                banner.line,
                "superseded-by",
                &message,
            ));
        }
        let mut reported: Vec<&str> = Vec::new();
        for s in &said {
            for other in &s.names {
                let back = names.get(other.as_str()).is_some_and(|n| n.contains(&record.rel));
                if back || reported.contains(&other.as_str()) {
                    continue;
                }
                reported.push(other);
                let verb = if s.claim == Claim::Supersedes { "supersedes" } else { "is superseded by" };
                let message = format!("{verb} {other}, which does not name it back");
                out.push(Finding::new(ID, "one-way", Severity::Medium, &record.rel, s.line, other, &message));
            }
        }
    }
    out
}

fn budgets(records: &[&DocFile], settings: &Map<String, Value>) -> Vec<Finding> {
    let max_bytes = limit(settings, MAX_BYTES);
    let max_amendments = limit(settings, MAX_AMENDMENTS);
    let source = settings.get(AMENDMENT.0).and_then(Value::as_str).unwrap_or(AMENDMENT.1);
    let amendment = regex::Regex::new(source).ok();
    let mut out = Vec::new();
    for record in records {
        let bytes = record.text.len() as u64;
        if bytes > max_bytes {
            let message = format!("{bytes} bytes (limit {max_bytes})");
            out.push(measured(Finding::new(ID, "size", Severity::Low, &record.rel, 0, "size", &message), bytes));
        }
        let Some(re) = amendment.as_ref() else { continue };
        let doc = record.doc();
        let headings = doc.headings().filter(|h| re.is_match(h.plain.trim())).count();
        let fields = doc.fields().iter().filter(|f| re.is_match(f.key.trim())).count();
        let n = (headings + fields) as u64;
        if n > max_amendments {
            let message = format!("{n} amendments (limit {max_amendments}): a new record says it more plainly");
            out.push(measured(
                Finding::new(ID, "amendments", Severity::Low, &record.rel, 0, "amendments", &message),
                n,
            ));
        }
    }
    out
}

fn measured(mut finding: Finding, measure: u64) -> Finding {
    finding.measure = Some(measure);
    finding
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_enforcement;
