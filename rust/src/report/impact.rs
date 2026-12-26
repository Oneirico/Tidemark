//! The change map as JSON, `tidemark/impact@1` (`schema/impact.schema.json`,
//! ADR-0006 §2.4). No time and no absolute path: the same trees give the
//! same bytes.
use serde_json::{Value, json};

use crate::engine::impact::{Impact, SCHEMA};

/// What the map was drawn against.
pub struct ImpactBase<'a> {
    /// As given to `--base`.
    pub reference: &'a str,
    pub commit: &'a str,
}

pub fn impact_json(map: &Impact, version: &str, base: &ImpactBase) -> String {
    let changed: Vec<Value> = map
        .changed
        .iter()
        .map(
            |c| json!({ "file": c.file, "language": c.language, "status": c.status.as_str(), "kind": c.kind.as_str() }),
        )
        .collect();
    let tests: Vec<Value> = map
        .tests
        .iter()
        .map(|t| {
            let reaches: Vec<Value> =
                t.reaches.iter().map(|r| json!({ "changed": r.changed, "path": r.path })).collect();
            json!({ "file": t.file, "language": t.language, "reaches": reaches, "rules": t.rules })
        })
        .collect();
    let unresolved: Vec<Value> =
        map.unresolved.iter().map(|u| json!({ "file": u.file, "line": u.line, "target": u.target })).collect();
    let rules: Vec<Value> = map
        .rules
        .iter()
        .map(|r| json!({ "name": r.name, "matched": r.matched, "tests": r.tests, "suites": r.suites }))
        .collect();
    let files: Vec<Value> = map
        .radius
        .files
        .iter()
        .map(|d| json!({ "file": d.file, "tier": d.tier.as_str(), "direct": d.direct, "transitive": d.transitive }))
        .collect();
    let at = &map.radius.thresholds;
    let radius = json!({
        "tier": map.radius.tier.as_str(),
        "dependents": map.radius.dependents,
        "thresholds": { "low": at.low, "medium": at.medium, "high": at.high },
        "files": files,
    });
    let doc = json!({
        "schema": SCHEMA,
        "tidemark": version,
        "base": { "ref": base.reference, "commit": base.commit },
        "changed": changed,
        "tests": tests,
        "unreached": map.unreached,
        "unmapped": map.unmapped,
        "unresolved": unresolved,
        "rules": rules,
        "radius": radius,
    });
    let mut text = serde_json::to_string_pretty(&doc).unwrap_or_default();
    text.push('\n');
    text
}
