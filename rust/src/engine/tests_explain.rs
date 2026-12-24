//! `explain` says of each check what a run and the schema hold.
use std::path::Path;

use super::*;

/// A check's own source, its tests left out.
fn source(id: &str) -> String {
    fn folder(dir: &Path, text: &mut String) {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            if entry.path().is_dir() {
                folder(&entry.path(), text);
            } else if !entry.file_name().to_string_lossy().starts_with("tests") {
                text.push_str(&std::fs::read_to_string(entry.path()).unwrap());
            }
        }
    }
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/checks");
    let name = id.replace('-', "_");
    let mut text = std::fs::read_to_string(dir.join(format!("{name}.rs"))).unwrap();
    folder(&dir.join(name), &mut text);
    text
}

#[test]
fn every_check_is_explained_with_its_own_words_and_settings() {
    for check in checks::all() {
        let e = explain(check.id()).unwrap();
        assert_eq!((e.title.as_str(), e.description.as_str()), (check.title(), check.description()));
        assert_eq!(Value::Object(e.settings.unwrap().own), check.settings());
        assert_eq!(explain(&format!("{}/some-rule", check.id())).unwrap().id, check.id());
    }
    assert_eq!(explain("nothing"), None);
}

#[test]
fn the_checks_accept_new_leaves_out_are_those_whose_source_marks_a_finding() {
    let marked: Vec<&str> =
        checks::all().iter().map(|c| c.id()).filter(|id| source(id).contains(".no_accept = ")).collect();
    assert_eq!(marked, HIGH_NEVER_ACCEPTED);
    assert_eq!(explain("hidden-unicode").unwrap().accept, Accept::NotHigh);
    assert_eq!(explain("size").unwrap().accept, Accept::Yes);
}

#[test]
fn the_languages_are_those_the_run_reads() {
    let of = |id: &str| explain(id).unwrap().reads.unwrap();
    assert_eq!(of("size"), "javascript, python, julia, shell, rust, go");
    assert_eq!(of("mcp-tools").split_once("; not ").unwrap().0, reads_by_pack("mcp-tools"));
    assert!(of("style-literals").contains("stylesheets"));
    assert!(of("doc-links").starts_with("no source file"));
}

fn reads_by_pack(id: &str) -> String {
    let check = checks::by_id(id).unwrap();
    let read = lang::packs().iter().filter(|p| crate::engine::languages::reads(check, p) == Some(true));
    read.map(|p| p.id).collect::<Vec<_>>().join(", ")
}

#[test]
fn a_finding_that_is_no_checks_is_explained_too() {
    for id in OTHERS {
        assert!(explain(id).is_some(), "{id}");
    }
    let own = |id: &str| explain(id).unwrap().settings.unwrap();
    assert_eq!(own("sarif:ruff").at, "sarif.ruff");
    assert!(own("sarif:ruff").own.contains_key("noAccept"));
    assert!(own("coverage").own.contains_key("layers") && own("mutation").own.contains_key("commands"));
    assert_eq!(explain("sarif:gitleaks").unwrap().accept, Accept::Never);
    assert_eq!(explain("sarif:ruff/F401").unwrap().accept, Accept::Yes);
    assert_eq!(explain("sarif:"), None);
}
