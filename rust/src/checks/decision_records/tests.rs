use std::path::Path;

use serde_json::json;

use super::*;
use crate::checks::documents::Documents;

fn decisions(statuses: &[(Status, &[&str])]) -> Documents {
    let mut d = Decisions::new(vec!["docs/adr/*.md".to_owned()]);
    d.number = Some(r"^adr-(\d{4})-".to_owned());
    for (status, words) in statuses {
        d.statuses.retain(|(s, _)| s != status);
        d.statuses.push((*status, words.iter().map(|w| (*w).to_owned()).collect()));
    }
    Documents { decisions: Some(d), ..Documents::default() }
}

fn run_on(documents: &Documents, files: &[(&str, &str)], settings: Value) -> Vec<Finding> {
    let docs: Vec<DocFile> =
        files.iter().map(|(rel, text)| DocFile::new((*rel).to_owned(), (*text).to_owned())).collect();
    let ctx = Ctx { documents, markdown: &docs, ..Ctx::new(Path::new("."), &[]) };
    let settings = settings.as_object().cloned().unwrap_or_default();
    assert_eq!(DecisionRecords.validate(&settings), Ok(()));
    let out = DecisionRecords.run(&ctx, &settings);
    out.into_iter()
        .filter_map(|o| match o {
            Output::Finding(f) => Some(f),
            _ => None,
        })
        .collect()
}

/// `file:rule:key`, sorted.
fn keys(files: &[(&str, &str)]) -> Vec<String> {
    keys_with(&decisions(&[]), files, json!({}))
}

fn keys_with(documents: &Documents, files: &[(&str, &str)], settings: Value) -> Vec<String> {
    let mut out: Vec<String> =
        run_on(documents, files, settings).iter().map(|f| format!("{}:{}:{}", f.file, f.rule, f.key)).collect();
    out.sort();
    out
}

const OLD: &str = "docs/adr/adr-0028-cache.md";
const NEW: &str = "docs/adr/adr-0031-no-cache.md";

#[test]
fn a_banner_that_says_superseded_under_an_accepted_status_is_reported() {
    let old = "# ADR-0028: Cache\n\n> **Superseded by [ADR-0031](adr-0031-no-cache.md)**\n\n**Status:** Accepted\n";
    let new = "# ADR-0031: No cache\n\n**Status:** Accepted\n\nSupersedes [ADR-0028](adr-0028-cache.md).\n";
    let found = run_on(&decisions(&[]), &[(OLD, old), (NEW, new)], json!({}));
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!((found[0].rule.as_str(), found[0].key.as_str(), found[0].line), ("status-body", "superseded-by", 3));
    assert_eq!(found[0].message, "the status is accepted but it says \"Superseded by ADR-0031\"");
    // Marked as it says, it passes.
    let marked = old.replace("Accepted", "Superseded by ADR-0031");
    assert!(keys(&[(OLD, &marked), (NEW, new)]).is_empty());
}

#[test]
fn partially_superseded_passes_and_a_quoted_or_passing_mention_is_no_claim() {
    let new = "**Status:** Accepted\n\nPartially supersedes ADR-0028 (§3 only).\n";
    // Without the word in its statuses, a partial supersession leaves it in force.
    let partial = "**Status:** Accepted\n\nPartially superseded by ADR-0031: §3 no longer holds.\n";
    assert!(keys(&[(OLD, partial), (NEW, new)]).is_empty());
    // With it, the record says so in its status, and passes.
    let words = decisions(&[(Status::Superseded, &["Superseded", "Partially superseded"])]);
    let marked = "**Status:** Partially superseded by ADR-0031\n\nSee ADR-0031 for §3.\n";
    assert!(keys_with(&words, &[(OLD, marked), (NEW, new)], json!({})).is_empty());
    // ...and a record of that repository that only says so in its body is reported.
    assert_eq!(
        keys_with(&words, &[(OLD, partial), (NEW, new)], json!({})),
        [format!("{OLD}:status-body:superseded-by")]
    );
    // Quoting the banner, or a word that is not followed by `by`, claims nothing.
    let quoted = "**Status:** Accepted\n\n- `Superseded by ADR-N` is the banner a replaced record opens with.\n- Superseded records stay in the folder.\n- Superseded by `apply_edits`, the old materializer.\n";
    assert!(keys(&[(OLD, quoted)]).is_empty());
}

#[test]
fn a_supersede_that_points_one_way_is_reported_on_the_record_that_claims_it() {
    let new = "**Status:** Accepted\n\nThis supersedes [the cache](adr-0028-cache.md).\n";
    let silent = "**Status:** Superseded\n\nWe cache.\n";
    assert_eq!(keys(&[(OLD, silent), (NEW, new)]), [format!("{NEW}:one-way:{OLD}")]);
    let banner = "**Status:** Superseded\n\nSuperseded by `docs/adr/adr-0031-no-cache.md`.\n";
    let mute = "**Status:** Accepted\n\nNo cache.\n";
    assert_eq!(keys(&[(OLD, banner), (NEW, mute)]), [format!("{OLD}:one-way:{NEW}")]);
    // Named back by link, path or number, it passes; so does a link to a non-record.
    let by_number = "**Status:** Superseded by ADR-31\n";
    assert!(keys(&[(OLD, by_number), (NEW, new)]).is_empty());
    let elsewhere = "**Status:** Accepted\n\nSupersedes [the old notes](../notes.md) and https://example.org/x.\n";
    assert!(keys(&[(OLD, silent), (NEW, elsewhere)]).is_empty());
    // A date or a section number is not a record's number.
    let dated = "**Status:** Accepted\n\nSupersedes the 0028 draft of 2026-07-04, §28.\n";
    assert!(keys(&[(OLD, silent), (NEW, dated)]).is_empty());
}

#[test]
fn a_supersede_names_only_decision_references_and_ends_at_a_list_separator() {
    // The issue's case (#10): `T-2` and `Phase-3` are not records 2 and 3, and
    // ADR-0001 is another item of the `Related:` list.
    let record = |n: &str| format!("docs/adr/adr-{n}-example.md");
    let plain = "# ADR\n\n**Status:** Accepted\n";
    let related = "# ADR-0004: Example\n\n**Status:** Accepted\n**Related:** supersedes the parked choice in [notes](./notes.md) · [ADR-0001](./adr-0001-example.md) · task T-2 (Phase-3)\n";
    let (one, two, three, four) = (record("0001"), record("0002"), record("0003"), record("0004"));
    let files = [(one.as_str(), plain), (two.as_str(), plain), (three.as_str(), plain), (four.as_str(), related)];
    assert!(keys(&files).is_empty(), "{:?}", keys(&files));
    // An issue's number is not a record's either.
    let issue = "**Status:** Accepted\n\nThis supersedes the cache (#2).\n";
    assert!(keys(&[(two.as_str(), plain), (four.as_str(), issue)]).is_empty());
    // The nearest miss still reports: the record's own prefix, written
    // either way, or an initialism.
    for named in ["ADR-0002", "adr-2", "RFC-2"] {
        let claims = format!("**Status:** Accepted\n\nThis supersedes {named} · see also T-3.\n");
        assert_eq!(
            keys(&[(two.as_str(), plain), (four.as_str(), &claims)]),
            [format!("{four}:one-way:{two}")],
            "{named}"
        );
    }
}

#[test]
fn two_records_with_one_number_are_each_reported_and_names_alone_never_are() {
    let a = "docs/adr/adr-0065-runs-alone.md";
    let b = "docs/adr/adr-0065-recorded-once.md";
    let text = "**Status:** Proposed\n";
    assert_eq!(keys(&[(a, text), (b, text)]), [format!("{b}:number:65"), format!("{a}:number:65")]);
    assert!(keys(&[(a, text), ("docs/adr/adr-0066-x.md", text), ("docs/adr/README.md", text)]).is_empty());
}

#[test]
fn a_record_over_its_size_or_amendment_budget_is_measured() {
    let amended = "# ADR\n\n**Status:** Accepted\n**Amended:** 2026-07-01\n\n## 2. Amendment 1\n\n## Amendment 2\n\n## Amended scope\n";
    let found = run_on(&decisions(&[]), &[(OLD, amended)], json!({ "maxBytes": 50 }));
    let got: Vec<(&str, Option<u64>)> = found.iter().map(|f| (f.rule.as_str(), f.measure)).collect();
    assert_eq!(got, [("size", Some(amended.len() as u64)), ("amendments", Some(4))]);
    // Within budget, and a heading that only mentions amending, pass.
    let within = "**Status:** Accepted\n\n## Amendment 1\n\n## How to amend this record\n";
    assert!(keys_with(&decisions(&[]), &[(OLD, within)], json!({ "maxAmendments": 1 })).is_empty());
}

#[test]
fn without_decisions_configured_nothing_is_read() {
    let old = "> Superseded by ADR-0031\n\n**Status:** Accepted\n";
    assert!(keys_with(&Documents::default(), &[(OLD, old)], json!({})).is_empty());
}

#[test]
fn settings_are_refused_by_name() {
    let bad = |v: Value| DecisionRecords.validate(v.as_object().unwrap_or(&Map::new()));
    assert_eq!(bad(json!({ "maxByte": 1 })), Err("maxByte: unknown setting".to_owned()));
    assert_eq!(bad(json!({ "proposedDays": 0 })), Err("proposedDays: must be an integer of at least 1".to_owned()));
    assert!(bad(json!({ "amendment": "(?=x)" })).is_err_and(|e| e.starts_with("amendment: not a pattern")));
    assert_eq!(git_limits(&Map::new()), (30, 5));
}

#[test]
fn a_claim_wrapped_over_lines_is_read_whole_and_reported_where_it_starts() {
    let new = "**Status:** Accepted\n\nSupersedes ADR-0028.\n";
    for claim in [
        "Superseded\nby ADR-0031",
        "Superseded by\n[ADR-0031](adr-0031-no-cache.md)",
        "**Superseded by\nADR-0031: no cache**",
    ] {
        let old = format!("**Status:** Accepted\n\nWe cache. It is fast.\n{claim}.\n");
        let found = run_on(&decisions(&[]), &[(OLD, &old), (NEW, new)], json!({}));
        let told: Vec<(&str, u32)> = found.iter().map(|f| (f.rule.as_str(), f.line)).collect();
        assert_eq!(told, [("status-body", 4)], "{claim}");
    }
    let one_way = run_on(
        &decisions(&[]),
        &[(OLD, "**Status:** Superseded\n"), (NEW, "**Status:** Accepted\n\nThis\nsupersedes\nADR-0028.\n")],
        json!({}),
    );
    assert_eq!(one_way.iter().map(|f| (f.rule.as_str(), f.line)).collect::<Vec<_>>(), [("one-way", 4)]);
}

#[test]
fn a_record_on_a_line_of_its_own_is_not_what_the_line_above_claims() {
    for apart in [
        "- Superseded by\n- ADR-0031",
        "Superseded by a cache.\nADR-0031 has the numbers",
        "| Superseded by |\n| ADR-0031 |",
        "Superseded by: nothing\nRelated: ADR-0031",
        "Superseded by\n\nADR-0031",
    ] {
        let old = format!("**Status:** Accepted\n\n{apart}\n");
        assert!(keys(&[(OLD, &old), (NEW, "**Status:** Accepted\n\nSee ADR-0028.\n")]).is_empty(), "{apart}");
    }
}

#[test]
fn a_record_named_before_the_verb_is_not_superseded_by_a_wrapped_sentence() {
    let of = |text: &str| keys(&[(OLD, "**Status:** Accepted\n"), (NEW, &format!("**Status:** Accepted\n\n{text}\n"))]);
    assert!(of("ADR-0028 is an alternative,\nnot a superseding decision.").is_empty());
    assert_eq!(of("This is a decision, superseding\nADR-0028."), [format!("{NEW}:one-way:{OLD}")]);
}

#[test]
fn a_claim_one_line_makes_is_reported_once() {
    let old = "**Status:** Accepted\n\nWe cache, though\nsuperseded by ADR-0031 in\npart.\n";
    let found = run_on(&decisions(&[]), &[(OLD, old), (NEW, "**Status:** Accepted\n")], json!({}));
    let told: Vec<(&str, u32)> = found.iter().map(|f| (f.rule.as_str(), f.line)).collect();
    assert_eq!(told, [("status-body", 3), ("one-way", 3)]);
}
