//! Which decisions a rule holds (#149). A `layers` or `calls` rule may name
//! the record it enforces (`"decision": "docs/arch/adr-0003.md"`); then a rule
//! naming a record that is gone or no longer stands is wrong (`stale-
//! enforcement`, gating), and, when the repository asks, an accepted record
//! no rule names is reported (`unenforced`, report-only: many decisions are
//! about process, and a record may say so in its `Enforced:` field).
use std::collections::BTreeMap;

use serde_json::{Map, Value};

use super::{ID, status_of};
use crate::checks::context::{Ctx, DocFile};
use crate::checks::documents::{Decisions, Status};
use crate::checks::finding::{Finding, Severity};

/// Whether accepted records no rule names are reported (default false).
pub const UNENFORCED: &str = "unenforced";
/// The field a record says it needs no rule in, and the word that says so.
pub const EXEMPT_FIELD: (&str, &str) = ("exemptField", "Enforced");
/// Where the rules are: the scanned repository's own Tidemark config.
const CONFIG: &str = ".tidemark/config.json";

pub fn findings(ctx: &Ctx, records: &[&DocFile], decisions: &Decisions, settings: &Map<String, Value>) -> Vec<Finding> {
    let named = named(ctx);
    let mut out = stale(&named, records, decisions);
    if settings.get(UNENFORCED).and_then(Value::as_bool) == Some(true) {
        let field = settings.get(EXEMPT_FIELD.0).and_then(Value::as_str).unwrap_or(EXEMPT_FIELD.1);
        out.extend(unenforced(&named, records, decisions, field));
    }
    out
}

/// Each record a rule names, with the rules that name it.
fn named(ctx: &Ctx) -> BTreeMap<String, Vec<String>> {
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (_, text) in ctx.read_tree(&[CONFIG.to_owned()]) {
        let Ok(config) = serde_json::from_str::<Value>(&text) else { continue };
        let Some(checks) = config.get("checks").and_then(Value::as_object) else { continue };
        for (check, settings) in checks {
            let rules = settings.get("rules").and_then(Value::as_array).into_iter().flatten();
            for (i, rule) in rules.enumerate() {
                let Some(record) = rule.get("decision").and_then(Value::as_str) else { continue };
                let name = rule.get("name").and_then(Value::as_str).map_or_else(|| format!("#{i}"), str::to_owned);
                out.entry(record.trim_start_matches("./").to_owned()).or_default().push(format!("{check} rule {name}"));
            }
        }
    }
    out
}

fn stale(named: &BTreeMap<String, Vec<String>>, records: &[&DocFile], decisions: &Decisions) -> Vec<Finding> {
    let mut out = Vec::new();
    for (record, rules) in named {
        let found = records.iter().find(|r| r.rel == *record);
        let status = found.and_then(|r| status_of(r.doc(), decisions)).map(|(s, value, _)| (s, value));
        let why = match (found, status) {
            (None, _) => "which is not a decision record".to_owned(),
            (_, Some((Status::Superseded | Status::Rejected | Status::Deprecated, value))) => {
                format!("whose status is \"{value}\"")
            }
            _ => continue,
        };
        let message = format!("{} enforces `{record}`, {why}: name the decision that stands.", rules.join(", "));
        let key = format!("stale-enforcement:{record}");
        out.push(Finding::new(ID, "stale-enforcement", Severity::Medium, CONFIG, 0, &key, &message));
    }
    out
}

fn unenforced(
    named: &BTreeMap<String, Vec<String>>,
    records: &[&DocFile],
    decisions: &Decisions,
    field: &str,
) -> Vec<Finding> {
    let mut out = Vec::new();
    for record in records.iter().filter(|r| !named.contains_key(&r.rel)) {
        let doc = record.doc();
        let accepted = status_of(doc, decisions).is_some_and(|(s, _, _)| s == Status::Accepted);
        let exempt = doc.field(field).is_some_and(|f| f.value.trim().to_lowercase().starts_with("no"));
        if !accepted || exempt {
            continue;
        }
        let message = format!(
            "No rule enforces this accepted decision: name it in a `layers` or `calls` rule's `decision`, or say `{field}: no — <why>`."
        );
        let mut f = Finding::new(ID, "unenforced", Severity::Low, &record.rel, 1, "unenforced", &message);
        f.advisory = true;
        out.push(f);
    }
    out
}
