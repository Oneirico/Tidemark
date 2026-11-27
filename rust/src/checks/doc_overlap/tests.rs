use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::DocOverlap;
use super::orphans::resolve;
use crate::checks::context::{Ages, Ctx, DocFile, SourceFile};
use crate::checks::finding::{Finding, Scope};
use crate::checks::{Check, Output};
use crate::lang::pack_of;

fn run(docs: &[(&str, String)], sources: &[(&str, &str)], settings: Value) -> Vec<Finding> {
    run_aged(docs, sources, settings, None)
}

fn run_aged(docs: &[(&str, String)], sources: &[(&str, &str)], settings: Value, ages: Option<&Ages>) -> Vec<Finding> {
    let markdown: Vec<DocFile> = docs.iter().map(|(rel, text)| DocFile::new((*rel).to_owned(), text.clone())).collect();
    let files: Vec<SourceFile> = sources
        .iter()
        .map(|(rel, text)| {
            let pack = pack_of(rel).unwrap();
            let test = rel.contains("tests");
            SourceFile::new(PathBuf::from(rel), (*rel).to_owned(), pack, test, Scope::Runtime, (*text).to_owned())
        })
        .collect();
    let settings = settings.as_object().cloned().unwrap();
    DocOverlap.validate(&settings).unwrap();
    let ctx = Ctx { markdown: &markdown, ages, ..Ctx::new(Path::new("."), &files) };
    let mut out: Vec<Finding> = DocOverlap
        .run(&ctx, &settings)
        .into_iter()
        .filter_map(|o| match o {
            Output::Finding(f) => Some(f),
            _ => None,
        })
        .collect();
    out.sort_by(|a, b| (&a.rule, &a.file, &a.key).cmp(&(&b.rule, &b.file, &b.key)));
    out
}

/// `n` words no other seed shares, as sentences.
fn words(seed: &str, n: usize) -> String {
    let w: Vec<String> = (0..n).map(|i| format!("{seed}{i}")).collect();
    w.chunks(12).map(|s| format!("{}.", s.join(" "))).collect::<Vec<_>>().join(" ")
}

/// `(rule, file, key)` of each finding that gates or reports.
fn found(findings: &[Finding]) -> Vec<(&str, &str, &str)> {
    findings.iter().map(|f| (f.rule.as_str(), f.file.as_str(), f.key.as_str())).collect()
}

/// Findings of every rule but the orphans.
fn overlaps(findings: &[Finding]) -> Vec<(&str, &str, &str)> {
    found(findings).into_iter().filter(|f| f.0 != "orphan").collect()
}

fn linked(docs: &[(&'static str, String)]) -> Vec<(&'static str, String)> {
    let index: Vec<String> = docs.iter().map(|(rel, _)| format!("- [{rel}]({rel})")).collect();
    let mut out = vec![("README.md", index.join("\n"))];
    out.extend(docs.iter().cloned());
    out
}

#[test]
fn a_document_restated_in_another_is_found_on_the_smaller() {
    let shared = words("plan", 300);
    let docs = linked(&[
        ("docs/plan.md", format!("# Plan\n\n{shared}\n")),
        ("docs/brief.md", format!("# Brief\n\n{}\n\n{shared}\n", words("brief", 150))),
    ]);
    let got = run(&docs, &[], json!({}));
    assert_eq!(overlaps(&got), [("restated", "docs/plan.md", "restates docs/brief.md")]);
    assert!(got[0].message.starts_with("100% "), "{}", got[0].message);
    assert!(!got[0].advisory);
}

#[test]
fn a_shared_paragraph_or_a_short_copy_is_not_restating() {
    let quote = words("quote", 40);
    let docs = linked(&[
        ("docs/a.md", format!("{}\n\n> {quote}\n", words("a", 300))),
        ("docs/b.md", format!("{}\n\n{quote}\n", words("b", 300))),
        // Identical, but too short to compare.
        ("docs/c.md", words("short", 150)),
        ("docs/d.md", words("short", 150)),
    ]);
    assert_eq!(overlaps(&run(&docs, &[], json!({}))), []);
    let looser = run(&docs, &[], json!({"minWords": 100}));
    assert_eq!(overlaps(&looser), [("restated", "docs/d.md", "restates docs/c.md")]);
}

#[test]
fn a_declared_mirror_passes_and_the_list_is_a_measure() {
    let body = words("lib", 300);
    let docs = linked(&[("docs/library/guide.md", body.clone()), ("bundle/docs/guide.md", body)]);
    let mirror =
        json!({"mirrors": [{"source": "docs/library/**", "copy": "bundle/docs/**", "generator": "build-bundle"}]});
    let got = run(&docs, &[], mirror);
    assert_eq!(overlaps(&got), [("mirrors", ".tidemark/config.json", "declared")]);
    assert_eq!(got[0].measure, Some(1));
    // Without it, the copy is found.
    assert_eq!(overlaps(&run(&docs, &[], json!({}))).len(), 1);
}

#[test]
fn a_mirror_that_copies_nothing_is_reported_but_does_not_gate() {
    let docs = linked(&[("docs/a.md", words("a", 300))]);
    let got = run(&docs, &[], json!({"mirrors": [{"source": "gone/**", "copy": "docs/a.md"}]}));
    let stale: Vec<&Finding> = got.iter().filter(|f| f.rule == "stale-mirror").collect();
    assert_eq!(stale.len(), 1);
    assert_eq!(stale[0].key, "gone/** -> docs/a.md");
    assert!(stale[0].advisory);
}

#[test]
fn documents_written_from_a_template_pass() {
    let template = format!("# Title\n\n## Context\n\n{}\n\n## Decision\n\n{}\n", words("tpl", 200), words("tplx", 100));
    let filled = |seed: &str| format!("{template}\n{}\n", words(seed, 120));
    let docs = linked(&[
        ("docs/adr/template.md", template.clone()),
        ("docs/adr/adr-0001.md", filled("one")),
        ("docs/adr/adr-0002.md", filled("two")),
    ]);
    assert!(!overlaps(&run(&docs, &[], json!({}))).is_empty(), "without the setting, the template is restated");
    assert_eq!(overlaps(&run(&docs, &[], json!({"templates": ["docs/adr/template.md"]}))), []);
}

const SOURCE: &str = "pub struct Item { pub active: bool, pub price: u64, pub count: u64 }

pub fn total(items: &[Item]) -> u64 {
    items.iter().filter(|i| i.active).map(|i| i.price * i.count).sum()
}
";

#[test]
fn a_code_block_copied_from_a_source_file_is_found() {
    let doc = format!(
        "# Totals\n\n{}\n\n```rust\npub fn total(items: &[Item]) -> u64 {{\n    items.iter().filter(|i| i.active).map(|i| i.price * i.count).sum()\n}}\n```\n",
        words("t", 50)
    );
    let docs = linked(&[("docs/totals.md", doc)]);
    let got = run(&docs, &[("src/lib.rs", SOURCE)], json!({}));
    assert_eq!(overlaps(&got), [("copied-code", "docs/totals.md", "copies src/lib.rs")]);
    assert_eq!(got[0].line, 5);
    // A mirror from source to document passes it.
    let mirror = json!({"mirrors": [{"source": "src/**", "copy": "docs/totals.md"}]});
    assert_eq!(
        overlaps(&run(&docs, &[("src/lib.rs", SOURCE)], mirror)),
        [("mirrors", ".tidemark/config.json", "declared")]
    );
}

#[test]
fn a_usage_line_or_code_of_its_own_is_not_copied() {
    let doc = "# Use\n\n```sh\ncargo test total\n```\n\n```rust\nlet sum = total(&basket.items);\nassert_eq!(sum, 42, \"the basket of the example costs this much\");\n```\n";
    let docs = linked(&[("docs/use.md", doc.to_owned())]);
    assert_eq!(overlaps(&run(&docs, &[("src/lib.rs", SOURCE)], json!({}))), []);
    // A test that holds the document's example pins it; it is not the copy's source.
    let pinned = linked(&[("docs/use.md", format!("```rust\n{SOURCE}```\n"))]);
    assert_eq!(overlaps(&run(&pinned, &[("src/tests.rs", SOURCE)], json!({}))), []);
    assert_eq!(overlaps(&run(&pinned, &[("src/lib.rs", SOURCE)], json!({}))).len(), 1);
}

#[test]
fn a_document_no_link_reaches_is_an_orphan_and_report_only() {
    let docs = vec![
        ("README.md", "See [the guide](docs/guide.md#start) and [the folder](docs/kb/).".to_owned()),
        ("docs/guide.md", "Back to [the top](../README.md); [ref][r].\n\n[r]: ./notes.md\n".to_owned()),
        ("docs/notes.md", "Linked by reference.".to_owned()),
        ("docs/kb/index.md", "Reached through its folder.".to_owned()),
        ("docs/lost.md", "Links [to itself](lost.md) and [away](https://example.com/lost.md).".to_owned()),
        ("CHANGELOG.md", "A root.".to_owned()),
        ("docs/old/x.md", "Ignored.".to_owned()),
    ];
    let got = run(&docs, &[], json!({"ignore": ["docs/old/**"]}));
    assert_eq!(found(&got), [("orphan", "docs/lost.md", "no inbound link")]);
    assert!(got[0].advisory);
}

#[test]
fn with_orphan_days_an_orphan_untouched_that_long_is_reported_and_a_fresh_or_new_one_is_not() {
    let docs = vec![
        ("docs/lost.md", "Nothing links here.".to_owned()),
        ("docs/fresh.md", "Nor here.".to_owned()),
        ("docs/new.md", "Never committed.".to_owned()),
    ];
    let day = |n: i64| n * 86_400;
    let last = [("docs/lost.md", day(5)), ("docs/fresh.md", day(80))];
    let ages = Ages {
        now: day(100),
        first: Default::default(),
        last: last.iter().map(|(p, t)| ((*p).to_owned(), *t)).collect(),
    };
    let got = run_aged(&docs, &[], json!({"orphanDays": 90}), Some(&ages));
    assert_eq!(found(&got), [("orphan", "docs/lost.md", "no inbound link")]);
    // Without git's ages, or without `orphanDays`, every orphan is shown.
    assert_eq!(run_aged(&docs, &[], json!({"orphanDays": 90}), None).len(), 3);
    assert_eq!(run_aged(&docs, &[], json!({}), Some(&ages)).len(), 3);
}

#[test]
fn a_link_resolves_from_its_document() {
    assert_eq!(resolve("docs/a/b.md", "../c.md#x").as_deref(), Some("docs/c.md"));
    assert_eq!(resolve("docs/b.md", "/README.md").as_deref(), Some("README.md"));
    assert_eq!(resolve("b.md", "./my%20doc.md?plain=1").as_deref(), Some("my doc.md"));
    assert_eq!(resolve("b.md", "../out.md"), None);
    assert_eq!(resolve("b.md", "#here"), None);
    assert_eq!(resolve("b.md", "mailto:a@b.c"), None);
    assert_eq!(resolve("b.md", "https://x.y/z.md"), None);
}

#[test]
fn settings_are_refused_by_name() {
    let refused = |v: Value| DocOverlap.validate(v.as_object().unwrap()).unwrap_err();
    assert!(refused(json!({"containment": 0})).contains("containment"));
    assert!(refused(json!({"containment": 1.5})).contains("containment"));
    assert!(refused(json!({"mirrors": [{"source": "a"}]})).contains("mirrors[0].copy: is required"));
    assert!(refused(json!({"mirrors": [{"source": "a", "copy": "b", "by": "x"}]})).contains("mirrors[0].by"));
    assert!(refused(json!({"minimum": 1})).contains("minimum: unknown"));
    assert!(refused(json!({"orphanDays": 0})).contains("orphanDays"));
}

#[test]
fn thousands_of_documents_are_compared_through_the_index() {
    let docs: Vec<(String, String)> =
        (0..3000).map(|i| (format!("docs/d{i}.md"), words(&format!("d{i}x"), 250))).collect();
    let refs: Vec<(&str, String)> = docs.iter().map(|(r, t)| (r.as_str(), t.clone())).collect();
    let start = std::time::Instant::now();
    let got = run(&refs, &[], json!({}));
    assert_eq!(overlaps(&got), []);
    assert_eq!(got.len(), 3000, "each is an orphan");
    assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
}
