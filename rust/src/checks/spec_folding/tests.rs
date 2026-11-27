use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::*;
use crate::checks::context::DocFile;
use crate::checks::documents::Documents;
use crate::checks::escape_hatches::testkit::repo;

const SPEC: &str = "# Billing

## Requirements

### Requirement: Invoices are numbered
Every invoice the ledger issues SHALL carry a number one greater than the last invoice of its
workspace, and numbers SHALL never be reused, even when an invoice is voided before it is sent.

#### Scenario: A second invoice
- **WHEN** a workspace issues its second invoice of the year
- **THEN** the invoice carries the number after the first one, and the first keeps its own number

### Requirement: Invoices are sent in the workspace currency
Every invoice SHALL be priced and sent in the currency the workspace chose when it was created,
and a change of currency SHALL apply only to the invoices issued after the change is saved.
";

/// Folded: its one requirement is in the spec, word for word.
const ADDED: &str = "## ADDED Requirements

### Requirement: Invoices are sent in the workspace currency
Every invoice SHALL be priced and sent in the currency the workspace chose when it was created,
and a change of currency SHALL apply only to the invoices issued after the change is saved.
";

/// Open: it restates the whole requirement, as a modification must, and its
/// scenario is unchanged, but the rule itself is not yet the spec's.
const MODIFIED: &str = "## MODIFIED Requirements

### Requirement: Invoices are numbered
Every invoice the ledger issues SHALL carry a number one greater than the last invoice of its
workspace in the same calendar year, numbering SHALL restart at one on the first of January, and
numbers SHALL never be reused, even when an invoice is voided before it is sent.

#### Scenario: A second invoice
- **WHEN** a workspace issues its second invoice of the year
- **THEN** the invoice carries the number after the first one, and the first keeps its own number
";

fn documents() -> Documents {
    let owned = |l: &[&str]| l.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    Documents {
        decisions: None,
        specs: owned(&["openspec/specs/**/spec.md"]),
        changes: Some(Changes {
            dirs: owned(&["openspec/changes/*"]),
            archived: owned(&["openspec/changes/archive/*"]),
            deltas: owned(&["specs/**/spec.md"]),
        }),
        homes: None,
    }
}

fn run(files: &[(&str, &str)], settings: Value, ages: Option<&Ages>) -> Vec<(String, String, String)> {
    let r = repo(files);
    let mut tree: Vec<String> = files.iter().map(|(rel, _)| (*rel).to_owned()).collect();
    tree.sort();
    let mut markdown: Vec<DocFile> = files
        .iter()
        .filter(|(rel, _)| rel.ends_with(".md"))
        .map(|(rel, text)| DocFile::new((*rel).to_owned(), (*text).to_owned()))
        .collect();
    markdown.sort_by(|a, b| a.rel.cmp(&b.rel));
    let documents = documents();
    let ctx = Ctx { tree: &tree, markdown: &markdown, documents: &documents, ages, ..Ctx::new(&r.0, &[]) };
    let settings = settings.as_object().cloned().unwrap_or_default();
    SpecFolding.validate(&settings).unwrap();
    let mut out: Vec<(String, String, String)> = SpecFolding
        .run(&ctx, &settings)
        .into_iter()
        .filter_map(|o| match o {
            Output::Finding(f) if f.advisory => Some((f.rule, f.key, f.file)),
            _ => None,
        })
        .collect();
    out.sort();
    out
}

const LIVE: &str = "openspec/changes/0042-currency/specs/billing/spec.md";

#[test]
fn a_change_whose_every_delta_is_in_the_specs_is_folded_and_a_restating_modification_is_not() {
    let files = [
        ("openspec/specs/billing/spec.md", SPEC),
        (LIVE, ADDED),
        ("openspec/changes/0042-currency/proposal.md", "Why: customers abroad were invoiced in dollars."),
        ("openspec/changes/0043-yearly-numbers/specs/billing/spec.md", MODIFIED),
        // Folded and archived, as it should be; and a change with no delta yet.
        ("openspec/changes/archive/2026-01-01-0007-currency/specs/billing/spec.md", ADDED),
        ("openspec/changes/0044-tax/proposal.md", SPEC),
    ];
    let found = run(&files, json!({}), None);
    assert_eq!(found, [("folded".to_owned(), "openspec/changes/0042-currency".to_owned(), LIVE.to_owned())]);
    // The modification restates most of its requirement: only a lower bar takes it.
    let low = run(&files, json!({"containment": 40}), None);
    assert_eq!(low.len(), 2, "{low:?}");
}

#[test]
fn one_section_not_in_the_specs_keeps_a_change_open() {
    let more = format!(
        "{ADDED}\n### Requirement: Credit notes\nA credit note SHALL reverse exactly one invoice and carry that invoice's number in its own title line.\n"
    );
    let files = [("openspec/specs/billing/spec.md", SPEC), (LIVE, more.as_str())];
    assert!(run(&files, json!({}), None).is_empty());
    // Without `documents.changes` there is nothing to read.
    let r = repo(&files);
    let none = Documents::default();
    let others: Vec<String> = files.iter().map(|(rel, _)| (*rel).to_owned()).collect();
    let ctx = Ctx { others: &others, documents: &none, ..Ctx::new(&r.0, &[]) };
    assert!(SpecFolding.run(&ctx, &serde_json::Map::new()).is_empty());
}

#[test]
fn a_change_no_commit_touched_for_stale_days_is_stale_and_one_being_written_is_not() {
    let day = |n: i64| n * 86_400;
    let files = [
        ("openspec/changes/0050-idle/proposal.md", "Idle."),
        ("openspec/changes/0050-idle/tasks.md", "- [ ] Do it."),
        ("openspec/changes/0051-recent/proposal.md", "Recent."),
        ("openspec/changes/0051-recent/tasks.md", "- [ ] Do it."),
        ("openspec/changes/0052-new-file/proposal.md", "Old proposal."),
        ("openspec/changes/0052-new-file/tasks.md", "Not committed yet."),
        ("openspec/changes/archive/0006-old/proposal.md", "Archived long ago."),
    ];
    let last = [
        ("openspec/changes/0050-idle/proposal.md", day(10)),
        ("openspec/changes/0050-idle/tasks.md", day(60)),
        ("openspec/changes/0051-recent/proposal.md", day(10)),
        ("openspec/changes/0051-recent/tasks.md", day(80)),
        ("openspec/changes/0052-new-file/proposal.md", day(1)),
        ("openspec/changes/archive/0006-old/proposal.md", day(1)),
    ];
    let ages =
        Ages { now: day(100), first: BTreeMap::new(), last: last.iter().map(|(p, t)| ((*p).to_owned(), *t)).collect() };
    let found = run(&files, json!({"staleDays": 30}), Some(&ages));
    let idle = "openspec/changes/0050-idle";
    assert_eq!(found, [("stale".to_owned(), idle.to_owned(), format!("{idle}/proposal.md"))]);
    // No ages (no git), or no `staleDays`: nothing is stale.
    assert!(run(&files, json!({"staleDays": 30}), None).is_empty());
    assert!(run(&files, json!({}), Some(&ages)).is_empty());
}

#[test]
fn settings_out_of_range_are_refused() {
    for bad in [json!({"containment": 0}), json!({"containment": 101}), json!({"staleDays": 0}), json!({"stale": 3})] {
        assert!(SpecFolding.validate(bad.as_object().unwrap()).is_err(), "{bad}");
    }
}
