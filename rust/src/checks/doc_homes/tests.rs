use std::path::Path;

use super::*;
use crate::checks::context::DocFile;
use crate::checks::documents::{Documents, Homes};

fn owned(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_owned()).collect()
}

fn homes() -> Homes {
    Homes { files: owned(&["docs/arch/**", "**/README.md", "AGENTS.md"]), generated: owned(&["site/reference/**"]) }
}

/// The files `doc-homes` reports among `markdown`, under `homes`.
fn flagged(homes: Option<Homes>, markdown: &[&str]) -> Vec<String> {
    let documents = Documents { homes, ..Documents::default() };
    let markdown: Vec<DocFile> = markdown.iter().map(|rel| DocFile::new((*rel).to_owned(), String::new())).collect();
    let ctx = Ctx { markdown: &markdown, documents: &documents, ..Ctx::new(Path::new("."), &[]) };
    let out = DocHomes.run(&ctx, &serde_json::Map::new());
    out.into_iter()
        .filter_map(|o| match o {
            Output::Finding(f) => {
                assert_eq!((f.rule.as_str(), f.key.as_str()), (RULE, RULE), "the key names no line");
                Some(f.file)
            }
            _ => None,
        })
        .collect()
}

#[test]
fn markdown_outside_the_homes_fails() {
    let planted = ["BRIEF-activity-and-health.md", "salvaged-docs-2026-10-18/notes.md", "docs/DRAFT-adr.markdown"];
    assert_eq!(flagged(Some(homes()), &planted), planted);
}

#[test]
fn markdown_in_a_home_or_declared_generated_passes() {
    let inside = ["docs/arch/adr-0001-x.md", "rust/README.md", "README.md", "AGENTS.md", "site/reference/api.md"];
    assert!(flagged(Some(homes()), &inside).is_empty());
}

#[test]
fn the_nearest_misses_are_not_homes() {
    // A home's name as a prefix of another folder, and a README by another name.
    let near = ["docs/architecture/plan.md", "rust/READMEs.md", "site/reference-draft.md"];
    assert_eq!(flagged(Some(homes()), &near), near);
}

#[test]
fn without_homes_markdown_may_live_anywhere() {
    assert!(flagged(None, &["BRIEF.md"]).is_empty());
}

#[test]
fn only_markdown_is_a_document() {
    use crate::checks::documents::is_markdown;
    assert!(is_markdown("a/B.md") && is_markdown("NOTES.MD") && is_markdown("x.markdown"));
    assert!(!is_markdown("notes.txt") && !is_markdown("page.mdx") && !is_markdown("md") && !is_markdown("a.md/b.rs"));
}

#[test]
fn settings_belong_to_documents() {
    let mut settings = serde_json::Map::new();
    assert!(DocHomes.validate(&settings).is_ok());
    settings.insert("homes".to_owned(), serde_json::json!([]));
    assert!(DocHomes.validate(&settings).unwrap_err().contains("documents.homes"));
}
