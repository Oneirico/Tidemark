use std::collections::BTreeMap;

use super::hotspots::rank;
use super::*;
use crate::checks::context::SourceFile;
use crate::checks::finding::{Scope as FileScope, Severity};
use crate::engine::baseline::Entry;

fn set(paths: &[&str]) -> BTreeSet<String> {
    paths.iter().map(|p| (*p).to_owned()).collect()
}

#[test]
fn the_mark_is_cut_to_the_changed_files_and_left_whole_without_them() {
    let entry = Entry::flat(1, None);
    let mark = Baseline {
        entries: BTreeMap::from([
            ("size|file|a.js|file".to_owned(), entry.clone()),
            ("size|file|b.js|file".to_owned(), entry),
        ]),
        floors: BTreeMap::from([
            ("test-count|a.test.js|tests".to_owned(), 3),
            ("test-count|b.test.js|tests".to_owned(), 2),
        ]),
    };
    let cut = in_files(mark.clone(), Some(&set(&["a.js", "b.test.js"])));
    assert_eq!(cut.entries.keys().collect::<Vec<_>>(), ["size|file|a.js|file"]);
    assert_eq!(cut.floors.keys().collect::<Vec<_>>(), ["test-count|b.test.js|tests"]);
    assert_eq!(in_files(mark.clone(), None), mark);
}

#[test]
fn the_scratch_folder_holds_the_other_files_only_and_is_gone_after() {
    let blobs: BTreeMap<String, Vec<u8>> = [
        (".env.example", "A=1\n"),
        ("ci/a.yml", "x: 1\n"),
        ("src/a.js", "export const a = 1;\n"),
        ("../escape.txt", "x"),
        (".git/config", "x"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v.as_bytes().to_vec()))
    .collect();
    let s = Scratch::new().unwrap();
    assert_eq!(s.write_others(&blobs).unwrap(), 2);
    assert!(s.path().join(".env.example").is_file());
    assert!(s.path().join("ci/a.yml").is_file());
    assert!(!s.path().join("src/a.js").exists(), "a source file is run from memory");
    assert!(!s.path().join(".git").exists());
    assert!(!s.path().parent().unwrap().join("escape.txt").exists());
    let dir = s.path().to_path_buf();
    drop(s);
    assert!(!dir.exists(), "the scratch folder outlived the run");
}

fn source(rel: &str, text: &str, is_test: bool) -> SourceFile {
    let pack = crate::lang::pack_of(rel).unwrap();
    SourceFile::new(rel.into(), rel.to_owned(), pack, is_test, FileScope::Runtime, text.to_owned())
}

#[test]
fn hotspots_rank_by_commits_then_path_and_carry_only_size_and_complexity() {
    let sources = [
        source("hot.js", "const a = 1;\n// note\n\nconst b = 2;\n", false),
        source("warm.js", "const c = 1;\n", false),
        source("t.test.js", "", true),
    ];
    let counts = BTreeMap::from([
        ("warm.js".to_owned(), 1),
        ("hot.js".to_owned(), 3),
        ("t.test.js".to_owned(), 1),
        ("README.md".to_owned(), 9),
    ]);
    let mut size = Finding::new("size", "file", Severity::Medium, "hot.js", 1, "file", "4 code lines");
    size.measure = Some(4);
    let other = Finding::new("stubs", "todo", Severity::Low, "hot.js", 1, "k", "m");
    let got = rank(&counts, &sources, &[size, other]);
    let rows: Vec<(&str, u32, u64, bool)> = got.iter().map(|h| (h.file.as_str(), h.commits, h.lines, h.test)).collect();
    assert_eq!(rows, [("hot.js", 3, 2, false), ("t.test.js", 1, 0, true), ("warm.js", 1, 1, false)]);
    let first = got.first().unwrap();
    assert_eq!(first.findings.len(), 1);
    assert_eq!((first.findings[0].check.as_str(), first.findings[0].measure), ("size", Some(4)));
}

#[test]
fn hotspots_stop_at_ten() {
    let sources: Vec<SourceFile> = (0..12).map(|i| source(&format!("f{i:02}.js"), "x\n", false)).collect();
    let counts: BTreeMap<String, u32> = (0..12).map(|i| (format!("f{i:02}.js"), 1)).collect();
    assert_eq!(rank(&counts, &sources, &[]).len(), 10);
}
