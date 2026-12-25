use super::*;
use crate::engine::config::load_config;

struct Repo(PathBuf);
impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn repo(files: &[(&str, &[u8])]) -> Repo {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let root = std::env::temp_dir().join(format!("tidemark-files-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for (rel, bytes) in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
    std::fs::create_dir_all(&root).unwrap();
    Repo(root)
}

fn rels(root: &Path) -> Vec<String> {
    let config = load_config(root).unwrap();
    collect_files(root, &config).unwrap().into_iter().map(|f| f.rel).collect()
}

#[test]
fn dependencies_and_build_output_are_skipped_their_neighbours_are_not() {
    let r = repo(&[
        ("src/a.ts", b"1"),
        ("node_modules/x/y.js", b"1"),
        ("pkg/node_modules/z.js", b"1"),
        ("node_modules_extra/k.js", b"1"),
        (".next/n.js", b"1"),
        (".next-cache/n.js", b"1"),
        ("nextjs/n.js", b"1"),
        ("dist/d.js", b"1"),
        ("README.md", b"1"),
    ]);
    assert_eq!(rels(&r.0), ["nextjs/n.js", "node_modules_extra/k.js", "src/a.ts"]);
}

#[test]
fn a_skipped_folder_is_named_though_its_files_are_not_listed() {
    let files: [(&str, &[u8]); 4] =
        [("src/a.ts", b"1"), ("rust/vendor/g/LICENSE", b"x"), ("node_modules/x/y.js", b"1"), ("vendored/v.ts", b"1")];
    let r = repo(&files);
    let config = load_config(&r.0).unwrap();
    let walked = collect_on(&r.0, &config, 1, None).unwrap();
    assert_eq!(walked.skipped, ["node_modules", "rust/vendor"]);
    assert!(!walked.tree.iter().any(|t| t.contains("vendor/")), "their files stay out of the tree");
    let blobs: BTreeMap<String, Vec<u8>> = files.iter().map(|(k, v)| ((*k).to_owned(), v.to_vec())).collect();
    assert_eq!(collect_blobs(&r.0, &blobs, &config).skipped, walked.skipped, "a commit's tree says the same");
}

#[test]
fn a_worktree_or_nested_repository_is_skipped_a_directory_merely_named_git_is_not() {
    let r = repo(&[
        (".git/HEAD", b"ref: refs/heads/main"),
        ("src/a.ts", b"1"),
        // An agent's worktree: `.git` is a file naming the main repository.
        (".claude/worktrees/w1/.git", b"gitdir: ../../../.git/worktrees/w1"),
        (".claude/worktrees/w1/src/a.ts", b"1"),
        ("libs/sub/.git/HEAD", b"ref: refs/heads/main"),
        ("libs/sub/s.ts", b"1"),
        // Not a repository: no `.git` entry, only names that look like one.
        ("git/g.ts", b"1"),
        (".github/scripts/h.js", b"1"),
        ("libs/other/.gitignore", b"x"),
        ("libs/other/o.ts", b"1"),
    ]);
    assert_eq!(rels(&r.0), [".github/scripts/h.js", "git/g.ts", "libs/other/o.ts", "src/a.ts"]);
}

#[test]
fn within_keeps_only_the_files_named_before_any_is_read() {
    let r = repo(&[("src/a.ts", b"1"), ("scratch/b.ts", b"1"), ("scratch/notes.txt", b"x"), ("scratch/n.md", b"x")]);
    let config = load_config(&r.0).unwrap();
    let within: BTreeSet<String> = ["src/a.ts".to_owned()].into();
    let got = collect_on(&r.0, &config, 1, Some(&within)).unwrap();
    let rels: Vec<&str> = got.files.iter().map(|f| f.rel.as_str()).collect();
    assert_eq!(rels, ["src/a.ts"]);
    assert!(got.others.is_empty() && got.markdown.is_empty(), "nothing outside `within` is seen");
    assert_eq!(got.tree, ["src/a.ts"]);
    let all = collect_on(&r.0, &config, 1, None).unwrap();
    assert_eq!(all.tree.len(), 4, "without `within`, the walk is the whole tree");
}

#[test]
fn sorted_by_the_whole_path_with_forward_slashes() {
    let r = repo(&[("a/x.ts", b"1"), ("a-b/x.ts", b"1"), ("a/b/c/d.ts", b"1"), ("z.ts", b"1")]);
    assert_eq!(rels(&r.0), ["a-b/x.ts", "a/b/c/d.ts", "a/x.ts", "z.ts"]);
}

#[test]
fn a_file_over_one_mebibyte_is_skipped_one_at_the_limit_is_read() {
    let at = vec![b'a'; 1024 * 1024];
    let over = vec![b'a'; 1024 * 1024 + 1];
    let r = repo(&[("at.js", &at), ("over.js", &over)]);
    assert_eq!(rels(&r.0), ["at.js"]);
}

#[test]
fn a_file_that_is_not_utf8_is_skipped() {
    let r = repo(&[("bad.js", b"const a = \"\xff\xfe\";"), ("good.js", "const a = \"é\";".as_bytes())]);
    assert_eq!(rels(&r.0), ["good.js"]);
}

#[test]
fn config_excludes_tests_and_tooling_are_applied() {
    let r = repo(&[
        (".tidemark/config.json", br#"{"exclude": ["gen/**"], "tooling": ["ops/**"]}"#),
        ("gen/g.ts", b"1"),
        ("docs/d.ts", b"1"),
        ("types/t.d.ts", b"1"),
        ("src/a.ts", b"1"),
        ("src/a.test.ts", b"1"),
        ("test/h.mjs", b"1"),
        ("scripts/s.ts", b"1"),
        ("ops/o.ts", b"1"),
    ]);
    let config = load_config(&r.0).unwrap();
    let files = collect_files(&r.0, &config).unwrap();
    let seen: Vec<(&str, bool, Scope)> = files.iter().map(|f| (f.rel.as_str(), f.is_test, f.scope)).collect();
    assert_eq!(
        seen,
        [
            ("ops/o.ts", false, Scope::Tooling),
            ("scripts/s.ts", false, Scope::Tooling),
            ("src/a.test.ts", true, Scope::Runtime),
            ("src/a.ts", false, Scope::Runtime),
            ("test/h.mjs", true, Scope::Runtime),
        ]
    );
    let a = files.iter().find(|f| f.rel == "src/a.ts").unwrap();
    assert_eq!((a.abs.clone(), a.text.as_str()), (r.0.join("src/a.ts"), "1"));
}

#[cfg(unix)]
#[test]
fn symlinks_are_not_followed() {
    let outside = repo(&[("secret.ts", b"1")]);
    let r = repo(&[("src/a.ts", b"1")]);
    std::os::unix::fs::symlink(&outside.0, r.0.join("linked")).unwrap();
    std::os::unix::fs::symlink(outside.0.join("secret.ts"), r.0.join("file.ts")).unwrap();
    assert_eq!(rels(&r.0), ["src/a.ts"]);
}

#[cfg(unix)]
#[test]
fn a_file_the_run_may_not_read_is_skipped() {
    use std::os::unix::fs::PermissionsExt;
    let r = repo(&[("locked.ts", b"1"), ("open.ts", b"1")]);
    let locked = r.0.join("locked.ts");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    // Root reads it regardless; then there is nothing to show.
    if std::fs::read(&locked).is_err() {
        assert_eq!(rels(&r.0), ["open.ts"]);
    }
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o644)).unwrap();
}

#[test]
fn markdown_is_read_though_exclude_holds_its_folder() {
    let config = load_config(Path::new("/nowhere")).unwrap();
    let blobs: BTreeMap<String, Vec<u8>> =
        [("docs/adr/b.md", "# B\n"), ("docs/adr/a.md", "# A\n"), ("docs/notes.md", "x")]
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v.as_bytes().to_vec()))
            .collect();
    let got = collect_blobs(Path::new("/nowhere"), &blobs, &config);
    let docs: Vec<&str> = got.markdown.iter().map(|d| d.rel.as_str()).collect();
    assert_eq!(docs, ["docs/adr/a.md", "docs/adr/b.md", "docs/notes.md"]);
    assert!(got.others.is_empty() && got.files.is_empty(), "exclude still governs the rest");
}

#[test]
fn files_held_in_memory_are_sorted_and_skipped_as_a_walk_would() {
    let root = Path::new("/nowhere");
    let config = load_config(root).unwrap();
    let big = vec![b'a'; 1024 * 1024 + 1];
    let blobs: BTreeMap<String, Vec<u8>> = [
        ("src/b.ts", b"1".as_slice()),
        ("src/a.ts", b"1"),
        ("node_modules/x/y.js", b"1"),
        ("node_modules_extra/k.js", b"1"),
        ("pkg/target/t.rs", b"1"),
        ("bad.js", b"\xff"),
        ("big.js", &big),
        ("README.md", b"x"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v.to_vec()))
    .collect();
    let got = collect_blobs(root, &blobs, &config);
    let rels: Vec<&str> = got.files.iter().map(|f| f.rel.as_str()).collect();
    assert_eq!(rels, ["node_modules_extra/k.js", "src/a.ts", "src/b.ts"]);
    assert_eq!(got.others, ["README.md"]);
    assert_eq!(got.files.first().map(|f| f.abs.clone()), Some(root.join("node_modules_extra/k.js")));
}

#[test]
fn every_markdown_file_is_read_whatever_exclude_says() {
    let root = Path::new("/nowhere");
    let config = load_config(root).unwrap();
    let blobs: BTreeMap<String, Vec<u8>> = [
        ("docs/arch/adr-0001.md", b"# One".as_slice()),
        ("README.md", b"x"),
        ("node_modules/p/README.md", b"x"),
        ("docs/notes.txt", b"x"),
        ("docs/bad.md", b"\xff"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v.to_vec()))
    .collect();
    let got = collect_blobs(root, &blobs, &config);
    let rels: Vec<&str> = got.markdown.iter().map(|m| m.rel.as_str()).collect();
    assert_eq!(rels, ["README.md", "docs/arch/adr-0001.md"]);
    assert_eq!(got.markdown.last().map(|m| m.text.as_str()), Some("# One"));
    // `exclude` still keeps them from the files other checks read.
    assert_eq!(got.others, ["README.md"]);
}

#[test]
fn a_missing_root_is_an_error_not_an_empty_run() {
    let root = std::env::temp_dir().join(format!("tidemark-files-missing-{}", std::process::id()));
    let config = load_config(&root).unwrap();
    assert!(matches!(collect_files(&root, &config), Err(Error::Io(_))));
}

#[test]
fn a_document_under_an_excluded_folder_is_read_but_never_as_code() {
    let config = br#"{"documents": {"specs": ["docs/specs/**/spec.md"]}}"#;
    let r = repo(&[
        (".tidemark/config.json", config),
        ("docs/specs/billing/spec.md", b"# Billing"),
        ("docs/specs/billing/notes.md", b"# Notes"),
        ("docs/specs/billing/spec.ts", b"1"),
    ]);
    let got = collect(&r.0, &load_config(&r.0).unwrap()).unwrap();
    // `docs/**` is excluded by default: the Markdown comes back as Markdown, never as code.
    let markdown: Vec<&str> = got.markdown.iter().map(|d| d.rel.as_str()).collect();
    assert_eq!(markdown, ["docs/specs/billing/notes.md", "docs/specs/billing/spec.md"]);
    assert_eq!(got.others, [".tidemark/config.json"]);
    assert!(got.files.is_empty());
    assert_eq!(got.tree.len(), 4, "the tree holds every path, excluded or not");
}

#[test]
fn a_folder_named_in_enter_is_walked_though_its_name_is_skipped_by_default() {
    let files: [(&str, &[u8]); 4] = [
        ("src/coverage/x.rs", b"fn f() {}"),
        ("src/coverage/node_modules/n.js", b"1"),
        ("lib/coverage/y.rs", b"fn g() {}"),
        (".tidemark/config.json", br#"{"enter": ["src/coverage/**"]}"#),
    ];
    let r = repo(&files);
    assert_eq!(rels(&r.0), ["src/coverage/x.rs"], "only the path named; `**` does not keep node_modules");
    let config = load_config(&r.0).unwrap();
    let walked = collect_on(&r.0, &config, 1, None).unwrap();
    assert_eq!(walked.skipped, ["lib/coverage", "src/coverage/node_modules"]);
    let blobs: BTreeMap<String, Vec<u8>> = files.iter().map(|(k, v)| ((*k).to_owned(), v.to_vec())).collect();
    assert_eq!(collect_blobs(&r.0, &blobs, &config).skipped, walked.skipped, "a commit's tree says the same");
}

#[test]
fn with_nothing_in_enter_coverage_is_skipped_at_any_depth() {
    let r = repo(&[("coverage/a.rs", b"fn f() {}"), ("src/coverage/x.rs", b"fn f() {}"), ("src/k.rs", b"fn k() {}")]);
    assert_eq!(rels(&r.0), ["src/k.rs"]);
}

#[test]
fn enter_reaches_a_skipped_folder_through_another_and_a_bare_name_anywhere() {
    let e = |globs: &[&str]| globs.iter().map(|g| (*g).to_owned()).collect::<Vec<_>>();
    assert!(entered("build", &e(&["build/src/**"])), "on the way to the path named");
    assert!(entered("build/src/out", &e(&["build/*/out"])));
    assert!(entered("a/b/coverage", &e(&["coverage"])), "no slash: a folder of that name anywhere");
    assert!(entered("a/b/coverage", &e(&["**/coverage/**"])));
    assert!(!entered("a/coverage/vendor", &e(&["a/coverage/**"])), "`**` never names the skipped folder");
    assert!(!entered("a/coveragex", &e(&["a/coverage"])));
    assert!(!entered("b/coverage", &e(&["a/coverage/**"])));
}

#[test]
fn a_stylesheet_is_read_and_stays_among_the_files_no_pack_reads_but_for_a_component() {
    let root = Path::new("/nowhere");
    let config = load_config(root).unwrap();
    let blobs: BTreeMap<String, Vec<u8>> = ["src/b.css", "src/a.vue", "docs/x.css", "src/c.scss"]
        .into_iter()
        .map(|rel| (rel.to_owned(), b"a{}".to_vec()))
        .collect();
    let got = collect_blobs(root, &blobs, &config);
    let sheets: Vec<&str> = got.stylesheets.iter().map(|s| s.rel.as_str()).collect();
    assert_eq!(sheets, ["src/a.vue", "src/b.css"]);
    assert_eq!(got.others, ["src/b.css", "src/c.scss"]);
    let files: Vec<&str> = got.files.iter().map(|f| f.rel.as_str()).collect();
    assert_eq!(files, ["src/a.vue"]);
}

/// #211: what a checkout holds of a file whose content it did not fetch.
#[test]
fn a_git_lfs_pointer_is_not_read_a_source_file_that_opens_like_one_is() {
    let pointer = format!("version https://git-lfs.github.com/spec/v1\noid sha256:{}\nsize 12345\n", "4d7a".repeat(16));
    let more = format!("{pointer}export const a = 1;\n");
    let files: [(&str, &[u8]); 6] = [
        ("a.js", pointer.as_bytes()),
        ("b.py", pointer.as_bytes()),
        ("c.css", pointer.as_bytes()),
        ("d.md", pointer.as_bytes()),
        ("e.js", more.as_bytes()),
        ("f.js", b"// version https://git-lfs.github.com/spec/v1\n"),
    ];
    let r = repo(&files);
    let config = load_config(&r.0).unwrap();
    let blobs: BTreeMap<String, Vec<u8>> = files.iter().map(|(k, v)| ((*k).to_owned(), v.to_vec())).collect();
    for read in [collect(&r.0, &config).unwrap(), collect_blobs(&r.0, &blobs, &config)] {
        assert_eq!(read.files.iter().map(|f| f.rel.as_str()).collect::<Vec<_>>(), ["e.js", "f.js"]);
        assert!(read.markdown.is_empty() && read.stylesheets.is_empty());
        assert_eq!(read.tree.len(), 6, "each is still in the tree, for a document that names it");
    }
}
