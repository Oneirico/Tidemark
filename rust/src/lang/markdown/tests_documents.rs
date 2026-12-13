//! The reader on real documents: Tidemark's own, and a fixture shaped like a
//! repository with an ADR folder and an OpenSpec tree (agent-slop.md §4, §5).
use std::path::{Path, PathBuf};

use super::*;

fn markdown_under(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            markdown_under(&path, out);
        } else if path.extension().is_some_and(|e| e == "md") {
            out.push(path);
        }
    }
}

fn load(path: &Path) -> Document {
    read(&std::fs::read_to_string(path).unwrap())
}

/// A link to a file in the same repository: not a URL, an anchor or an email.
fn local(target: &str) -> Option<&str> {
    let external = target.contains("://") || target.starts_with(['#', '/']) || target.starts_with("mailto:");
    let path = target.split('#').next().unwrap_or_default();
    (!external && !path.is_empty()).then_some(path)
}

#[test]
fn tidemark_s_own_documents_read_with_their_links_and_records() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = vec![repo.join("README.md"), repo.join("AGENTS.md"), repo.join("CHANGELOG.md")];
    markdown_under(&repo.join("docs"), &mut files);
    assert!(files.len() >= 10, "{files:?}");
    let mut records = 0;
    for path in &files {
        let doc = load(path);
        // Forward slashes on every system, as a run names a file (#45).
        let rel = path.strip_prefix(repo).unwrap().components();
        let name = rel.map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/");
        assert!(doc.headings().next().is_some(), "{name}: no heading");
        for block in &doc.blocks {
            assert!(
                !matches!(block.kind, Kind::Code { closed: false, .. }),
                "{name}:{}: fence left open",
                block.lines.start
            );
        }
        // Every relative link the reader finds names a file that exists: the
        // targets come out whole, with no title or anchor attached.
        for link in doc.links() {
            if let Some(target) = local(&link.target) {
                let resolved = path.parent().unwrap().join(target);
                assert!(resolved.exists(), "{name}:{}: {} does not exist", link.line, link.target);
            }
        }
        if name.starts_with("docs/arch/adr-") {
            records += 1;
            let status = doc.field("Status").unwrap_or_else(|| panic!("{name}: no status"));
            assert!(["Proposed", "Accepted"].contains(&status.value.as_str()), "{name}: {status:?}");
            assert!(doc.headings().next().is_some_and(|h| h.text.starts_with("ADR-")), "{name}");
        }
    }
    assert!(records >= 3);
}

fn fixture(rel: &str) -> Document {
    load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src/lang/markdown/fixtures").join(rel))
}

#[test]
fn an_adr_folder_states_status_in_three_ways() {
    // A label line, with words after the status word.
    let scope = fixture("docs/arch/adr-0001-scope.md");
    let status = scope.field("status").unwrap();
    assert_eq!((status.value.as_str(), status.line), ("Proposed — implemented behind a flag", 3));
    let titles: Vec<&str> = scope.headings().map(|h| h.text.as_str()).collect();
    assert_eq!(titles, vec!["ADR-0001 — What the product is for", "Context", "Decision", "Consequences"]);
    // What #91 reads: the names in the Decision section, and only there.
    let decision = scope.sections().into_iter().find(|s| scope.blocks[s.heading].text == "Decision").unwrap();
    let named: Vec<&str> = scope.blocks[decision.heading + 1..decision.end]
        .iter()
        .flat_map(|b| b.code.iter().map(|c| c.text.as_str()))
        .collect();
    assert_eq!(named, vec!["billing.numbering", "invoice-cli"]);
    let fence = &scope.blocks[decision.end - 1];
    assert_eq!(
        (fence.kind.clone(), fence.text.as_str()),
        (Kind::Code { info: Some("sh".into()), closed: true }, "npm run invoices:check")
    );
    let items: Vec<Option<bool>> = scope
        .blocks
        .iter()
        .filter_map(|b| match b.kind {
            Kind::Item { task } => Some(task),
            _ => None,
        })
        .collect();
    assert_eq!(items, vec![None, None, Some(false), Some(true)]);

    // A banner that contradicts the status field: both are there to compare (#87).
    let storage = fixture("docs/arch/adr-0002-storage.md");
    let banner = storage.blocks.first().unwrap();
    assert_eq!(banner.kind, Kind::Quote);
    assert!(banner.plain.starts_with("Superseded by ADR-0003"), "{}", banner.plain);
    assert_eq!(banner.links.first().map(|l| l.target.as_str()), Some("adr-0003-ledger.md"));
    assert_eq!(storage.field("Status").map(|f| f.value), Some("Accepted".into()));
    assert_eq!(storage.field("Amended").map(|f| f.value), Some("2026-08-01 (§2), 2026-09-12 (§3)".into()));

    // Front matter, and a reference link.
    let ledger = fixture("docs/arch/adr-0003-ledger.md");
    assert_eq!(ledger.field("status").map(|f| f.value), Some("Accepted".into()));
    assert_eq!(ledger.field("supersedes").map(|f| f.value), Some("[ADR-0002]".into()));
    let targets: Vec<&str> = ledger.links().map(|l| l.target.as_str()).collect();
    assert_eq!(targets, vec!["adr-0002-storage.md", "adr-0002-storage.md"]);

    // An index is a table: its links are still links.
    let index = fixture("docs/arch/README.md");
    assert_eq!(index.links().count(), 3);
}

#[test]
fn an_openspec_tree_reads_as_requirements_scenarios_and_tasks() {
    let spec = fixture("openspec/specs/billing/spec.md");
    let requirements: Vec<&str> = spec.headings().filter_map(|h| h.text.strip_prefix("Requirement: ")).collect();
    assert_eq!(requirements, vec!["Invoices are issued"]);

    let delta = fixture("openspec/changes/0042-invoices-are-numbered/specs/billing/spec.md");
    let level2: Vec<&str> =
        delta.headings().filter(|h| h.kind == Kind::Heading { level: 2 }).map(|h| h.text.as_str()).collect();
    assert_eq!(level2, vec!["ADDED Requirements", "MODIFIED Requirements"]);
    // A MODIFIED block restates the requirement whole: its prose is the spec's (#90).
    let prose = |d: &Document| d.blocks.iter().map(|b| b.plain.clone()).collect::<Vec<_>>().join("\n");
    let modified =
        delta.sections().into_iter().find(|s| delta.blocks[s.heading].text == "MODIFIED Requirements").unwrap();
    let restated: Vec<String> =
        delta.blocks[modified.heading + 1..modified.end].iter().map(|b| b.plain.clone()).collect();
    assert!(restated.iter().all(|p| prose(&spec).contains(p.as_str())), "{restated:?}");
    assert!(restated.contains(&"WHEN an order completes".to_owned()), "{restated:?}");

    let tasks = fixture("openspec/changes/0042-invoices-are-numbered/tasks.md");
    let ticked: Vec<bool> = tasks
        .blocks
        .iter()
        .filter_map(|b| match b.kind {
            Kind::Item { task: Some(done) } => Some(done),
            _ => None,
        })
        .collect();
    assert_eq!(ticked, vec![true, false, false]);

    let proposal = fixture("openspec/changes/0042-invoices-are-numbered/proposal.md");
    let code: Vec<&str> = proposal.blocks.iter().flat_map(|b| b.code.iter().map(|c| c.text.as_str())).collect();
    assert_eq!(code, vec!["billing", "src/billing/numbering.ts"]);
}
