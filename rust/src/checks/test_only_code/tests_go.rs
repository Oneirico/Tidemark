//! `test-only-code` over Go (#134): a package is its folder, and `go.mod`
//! says which folder an import lands in.
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;

/// The files reported, with `go.mod` (its path and text) written under a
/// fresh root when given.
fn reported(go_mod: Option<(&str, &str)>, files: &[(&str, &str)]) -> Vec<String> {
    static RUN: AtomicUsize = AtomicUsize::new(0);
    let n = RUN.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!("tidemark-test-only-go-{}-{n}", std::process::id()));
    let mut others = Vec::new();
    if let Some((rel, text)) = go_mod {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
        others.push(rel.to_owned());
    }
    let sources: Vec<SourceFile> = files
        .iter()
        .map(|(rel, text)| {
            let pack = crate::lang::pack_of(rel).unwrap();
            let is_test = rel.ends_with("_test.go");
            SourceFile::new(PathBuf::from(rel), (*rel).to_owned(), pack, is_test, Scope::Runtime, (*text).to_owned())
        })
        .collect();
    let ctx = Ctx { others: &others, ..Ctx::new(&root, &sources) };
    let mut found: Vec<String> = TestOnlyCode
        .run(&ctx, &serde_json::Map::new())
        .into_iter()
        .filter_map(|o| match o {
            Output::Finding(f) => Some(f.file),
            _ => None,
        })
        .collect();
    let _ = std::fs::remove_dir_all(&root);
    found.sort();
    found
}

const GO_MOD: &str = "module example.com/app\n\ngo 1.22\n";

const FILES: &[(&str, &str)] = &[
    (
        "cmd/app/main.go",
        "package main\n\nimport (\n\t\"fmt\"\n\n\t\"example.com/app/internal/db\"\n)\n\nfunc main() { fmt.Println(db.Open()) }\n",
    ),
    ("internal/db/conn.go", "package db\n\nfunc Open() int { return 1 }\n"),
    ("internal/db/db_test.go", "package db\n\nimport \"testing\"\n\nfunc TestOpen(t *testing.T) { Open() }\n"),
    // Only tests import it, its own external test among them: two files, one finding.
    ("internal/legacy/a.go", "package legacy\n\nfunc A() {}\n"),
    ("internal/legacy/b.go", "package legacy\n\nfunc B() {}\n"),
    ("internal/legacy/legacy_test.go", "package legacy_test\n\nimport \"example.com/app/internal/legacy\"\n"),
    (
        "cmd/app/main_test.go",
        "package main\n\nimport (\n\t\"testing\"\n\n\tl \"example.com/app/internal/legacy\"\n\t\"example.com/app/pkg/client\"\n\t\"github.com/other/util\"\n)\n",
    ),
    // Not under `internal/`: another module may import it.
    ("pkg/client/client.go", "package client\n\nfunc New() {}\n"),
    // Shares its last segment with a third-party package a test imports.
    ("internal/util/util.go", "package util\n\nfunc U() {}\n"),
];

#[test]
fn an_internal_package_only_tests_import_is_reported_once() {
    assert_eq!(reported(Some(("go.mod", GO_MOD)), FILES), ["internal/legacy/a.go"]);
}

#[test]
fn a_package_runtime_imports_a_public_one_and_a_third_party_namesake_are_not() {
    // `internal/legacy` wired into the binary: nothing is left to report.
    let mut wired = FILES.to_vec();
    wired.push(("cmd/app/wire.go", "package main\n\nimport _ \"example.com/app/internal/legacy\"\n"));
    assert_eq!(reported(Some(("go.mod", GO_MOD)), &wired), Vec::<String>::new());
}

#[test]
fn without_go_mod_no_import_is_placed() {
    assert_eq!(reported(None, FILES), Vec::<String>::new());
}

#[test]
fn a_module_in_a_subfolder_maps_its_own_imports() {
    let files: Vec<(String, String)> = FILES.iter().map(|(r, t)| (format!("svc/{r}"), (*t).to_owned())).collect();
    let files: Vec<(&str, &str)> = files.iter().map(|(r, t)| (r.as_str(), t.as_str())).collect();
    assert_eq!(reported(Some(("svc/go.mod", GO_MOD)), &files), ["svc/internal/legacy/a.go"]);
}
