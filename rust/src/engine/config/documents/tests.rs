use std::path::{Path, PathBuf};

use serde_json::json;

use super::*;
use crate::checks::documents::Change;
use crate::lang::markdown;

fn parse(value: Value) -> Result<Documents, Vec<String>> {
    let mut errors = Vec::new();
    let out = read_documents(&value, &mut errors);
    if errors.is_empty() { Ok(out) } else { Err(errors) }
}

/// What a repository with an ADR folder and an OpenSpec tree writes.
fn conventions() -> Value {
    json!({
        "decisions": {
            "files": ["docs/arch/adr-*.md"],
            "number": "^adr-(\\d{4})-",
            "statuses": { "superseded": ["Superseded", "Partially superseded"] }
        },
        "specs": ["openspec/specs/**/spec.md"],
        "changes": {
            "dirs": ["openspec/changes/*"],
            "archived": ["openspec/changes/archive/*"],
            "deltas": ["specs/**/spec.md"]
        }
    })
}

#[test]
fn conventions_are_typed_with_defaults_for_what_is_left_out() {
    let d = parse(conventions()).unwrap();
    let decisions = d.decisions.clone().unwrap();
    assert_eq!(decisions.status_field, "Status");
    assert_eq!(decisions.number.as_deref(), Some("^adr-(\\d{4})-"));
    assert_eq!(decisions.status_of("Partially superseded by ADR-9"), Some(Status::Superseded));
    assert_eq!(decisions.status_of("Deprecated"), Some(Status::Deprecated), "an unnamed class keeps its word");
    assert!(d.is_decision("docs/arch/adr-0001-scope.md") && !d.is_decision("docs/arch/README.md"));
    assert!(d.is_spec("openspec/specs/billing/spec.md"));
    assert_eq!(parse(json!({})).unwrap(), Documents::default());
}

#[test]
fn a_misspelt_or_contradictory_convention_is_refused() {
    let errors = parse(json!({
        "decision": {},
        "decisions": { "file": [], "number": "adr-\\d+", "statusField": " ",
            "statuses": { "approved": ["Approved"], "accepted": ["Done"], "rejected": ["done", ""] } },
        "changes": { "archive": [] },
        "specs": "openspec"
    }))
    .unwrap_err();
    for want in [
        "documents.decision: unknown setting",
        "documents.decisions.files: required",
        "documents.decisions.file: unknown setting",
        "documents.decisions.number: must have exactly one group, the number",
        "documents.decisions.statusField: must be a non-empty string",
        "documents.decisions.statuses.approved: unknown status, expected one of proposed, accepted",
        "documents.decisions.statuses.rejected: a word must not be empty",
        "documents.decisions.statuses: \"done\" is both accepted and rejected",
        "documents.changes.dirs: required",
        "documents.changes.archive: unknown setting",
        "documents.specs: must be an array",
    ] {
        assert!(errors.iter().any(|e| e.starts_with(want)), "{want}: {errors:#?}");
    }
    let bad = parse(json!({ "decisions": { "files": [], "number": "(" } })).unwrap_err();
    assert!(
        bad.first().is_some_and(|e| e.starts_with("documents.decisions.number: not a regular expression")),
        "{bad:?}"
    );
    // The nearest case that must pass: the same word twice in one class.
    assert!(parse(json!({ "decisions": { "files": [], "statuses": { "accepted": ["Done", "done"] } } })).is_ok());
}

fn fixture_files(dir: &Path, root: &Path, out: &mut Vec<String>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            fixture_files(&path, root, out);
        } else {
            out.push(path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"));
        }
    }
}

#[test]
fn the_conventions_and_the_reader_sort_a_repository_s_documents() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/lang/markdown/fixtures");
    let mut files = Vec::new();
    fixture_files(&root, &root, &mut files);
    let d = parse(conventions()).unwrap();
    let decisions = d.decisions.clone().unwrap();
    let changes = d.changes.clone().unwrap();
    let mut statuses = Vec::new();
    let mut live = Vec::new();
    for rel in &files {
        let doc = markdown::read(&std::fs::read_to_string(root.join(rel)).unwrap());
        if d.is_decision(rel) {
            let value = doc.field(&decisions.status_field).map(|f| f.value).unwrap_or_default();
            statuses.push((rel.rsplit('/').next().unwrap().to_owned(), decisions.status_of(&value)));
        }
        if let Some(change) = changes.change_of(rel).filter(|c| !c.archived) {
            live.push((change.dir.clone(), changes.is_delta(&change, rel), doc.headings().count()));
        }
    }
    assert_eq!(
        statuses,
        vec![
            ("adr-0001-scope.md".to_owned(), Some(Status::Proposed)),
            ("adr-0002-storage.md".to_owned(), Some(Status::Accepted)),
            ("adr-0003-ledger.md".to_owned(), Some(Status::Accepted)),
        ]
    );
    let dir = "openspec/changes/0042-invoices-are-numbered".to_owned();
    assert_eq!(live, vec![(dir.clone(), false, 3), (dir.clone(), true, 6), (dir, false, 1)]);
    let archived = changes.change_of("openspec/changes/archive/2026-10-01-0007-billing-exists/proposal.md");
    assert!(archived.is_some_and(|c: Change| c.archived));
    let number = regex::Regex::new(decisions.number.as_deref().unwrap()).unwrap();
    let numbers: Vec<&str> =
        statuses.iter().filter_map(|(name, _)| number.captures(name)?.get(1)).map(|m| m.as_str()).collect();
    assert_eq!(numbers, vec!["0001", "0002", "0003"]);
}

#[test]
fn homes_are_a_closed_list_with_generated_files_apart() {
    let d = parse(json!({ "homes": { "files": ["docs/**"], "generated": ["site/**"] } })).unwrap();
    let homes = d.homes.unwrap();
    assert!(homes.allows("docs/a.md") && homes.allows("site/b.md") && !homes.allows("BRIEF.md"));
    assert!(parse(json!({})).unwrap().homes.is_none(), "absent, there are no homes");
    for (bad, says) in [
        (json!({ "homes": ["docs/**"] }), "documents.homes: must be an object"),
        (json!({ "homes": { "generated": [] } }), "documents.homes.files: required"),
        (json!({ "homes": { "files": [], "mirrors": [] } }), "documents.homes.mirrors: unknown setting"),
    ] {
        assert!(parse(bad).unwrap_err().iter().any(|e| e == says), "{says}");
    }
}
