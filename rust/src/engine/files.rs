//! Which files a run looks at, read once: every check shares the result.
use std::collections::{BTreeMap, BTreeSet};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::checks::context::{DocFile, MAX_BYTES, SourceFile};
use crate::checks::documents::is_markdown;
use crate::checks::finding::Scope;
use crate::checks::glob::matches_any;
use crate::checks::parallel;
use crate::engine::Error;
use crate::engine::config::Config;
use crate::lang;

// Never authored source: dependencies, build output, caches, virtualenvs.
const ALWAYS_SKIPPED_DIRS: &[&str] = &[
    "node_modules",
    ".git",
    "dist",
    "build",
    "out",
    "coverage",
    ".turbo",
    ".venv",
    "venv",
    "__pycache__",
    ".pytest_cache",
    ".mypy_cache",
    ".ruff_cache",
    "vendor",
    "site-packages",
    "target",
];

fn always_skipped(name: &str) -> bool {
    ALWAYS_SKIPPED_DIRS.contains(&name) || name.starts_with(".next")
}

/// Whether the walk descends into `dir`, named `name`: what a check sees.
pub fn walked(name: &str, dir: &Path) -> bool {
    !always_skipped(name) && !another_repository(dir)
}

/// A file the run may not read is skipped, as git would skip it; any other
/// failure is real and the run must not pretend it saw the file.
fn denied(e: &std::io::Error) -> bool {
    e.kind() == ErrorKind::PermissionDenied
}

fn io_error(path: &Path, e: &std::io::Error) -> Error {
    Error::Io(format!("{}: {e}", path.display()))
}

/// What a run reads: the source files, and the paths of the rest.
pub struct Collected {
    /// Every file a pack reads, sorted by `rel`.
    pub files: Vec<SourceFile>,
    /// Every other file, by `rel`, sorted: some checks read these as text.
    pub others: Vec<String>,
    /// Every Markdown file, read whatever `exclude` says (ADR-0003 §7.2:
    /// its defaults hold `docs/**`), sorted by `rel`. One that is too large
    /// or not UTF-8 is left out, as a source file would be.
    pub markdown: Vec<DocFile>,
    /// Every file found, excluded or not, by `rel`, sorted: what is in the
    /// tree, for a check that asks whether a path a document names exists.
    pub tree: Vec<String>,
}

/// Every file under `root` the config does not exclude: source files read
/// and parsed on demand, the rest by path.
pub fn collect(root: &Path, config: &Config) -> Result<Collected, Error> {
    collect_on(root, config, parallel::workers(None), None)
}

/// `collect`, reading the files on `workers` threads (#77), and with `within`
/// only those (what git tracks or would, #123), before any is read. The first
/// file that fails, in walk order, is the error, as it was read one at a time.
pub fn collect_on(
    root: &Path,
    config: &Config,
    workers: usize,
    within: Option<&BTreeSet<String>>,
) -> Result<Collected, Error> {
    let mut found = Vec::new();
    walk(root, "", &mut found)?;
    found.retain(|(_, rel)| within.is_none_or(|w| w.contains(rel)));
    let mut sort = Sorter::new(config);
    found.retain(|(_, rel)| sort.wants(rel));
    let texts = parallel::map(&found, 32, workers, |(abs, _)| read_source(abs));
    for ((abs, rel), text) in found.into_iter().zip(texts) {
        sort.add(abs, rel, text?);
    }
    Ok(sort.done())
}

/// The same as `collect`, over files held in memory (a commit's tree, #51):
/// `blobs` by path relative to `root`, which is only where they would be.
/// The directories a walk skips are skipped here too.
pub fn collect_blobs(root: &Path, blobs: &BTreeMap<String, Vec<u8>>, config: &Config) -> Collected {
    let mut sort = Sorter::new(config);
    for (rel, bytes) in blobs {
        if rel.split('/').rev().skip(1).any(always_skipped) || !sort.wants(rel) {
            continue;
        }
        let small = bytes.len() as u64 <= MAX_BYTES;
        let text = small.then(|| String::from_utf8(bytes.clone()).ok()).flatten();
        sort.add(root.join(rel), rel.clone(), text);
    }
    sort.done()
}

/// Sorts what a run found into source files and the rest.
struct Sorter<'a> {
    config: &'a Config,
    files: Vec<SourceFile>,
    others: Vec<String>,
    markdown: Vec<DocFile>,
    tree: Vec<String>,
}

impl<'a> Sorter<'a> {
    fn new(config: &'a Config) -> Sorter<'a> {
        Sorter { config, files: Vec::new(), others: Vec::new(), markdown: Vec::new(), tree: Vec::new() }
    }

    /// A source file the config does not exclude, or any Markdown file: its
    /// text is wanted. Any other file it does not exclude is kept by path.
    fn wants(&mut self, rel: &str) -> bool {
        // `exclude` holds `docs/**` by default: it is about code, not documents.
        self.tree.push(rel.to_owned());
        let doc = is_markdown(rel);
        if matches_any(rel, &self.config.exclude) {
            return doc;
        }
        if lang::pack_of(rel).is_none() {
            self.others.push(rel.to_owned());
            return doc;
        }
        true
    }

    /// `text`: None when too large, not UTF-8, or not ours to read.
    fn add(&mut self, abs: PathBuf, rel: String, text: Option<String>) {
        if is_markdown(&rel) {
            if let Some(text) = text {
                self.markdown.push(DocFile::new(rel, text));
            }
            return;
        }
        let (Some(pack), Some(text)) = (lang::pack_of(&rel), text) else { return };
        let config = self.config;
        let is_test = matches_any(&rel, &config.tests);
        let scope = if matches_any(&rel, &config.tooling) { Scope::Tooling } else { Scope::Runtime };
        self.files.push(SourceFile::new(abs, rel, pack, is_test, scope, text));
    }

    fn done(mut self) -> Collected {
        // The walk is sorted per directory; `a-b/x` and `a/x` sort differently as
        // whole paths, and the contract is the whole path.
        self.files.sort_by(|a, b| a.rel.cmp(&b.rel));
        self.others.sort();
        self.markdown.sort_by(|a, b| a.rel.cmp(&b.rel));
        self.tree.sort();
        Collected { files: self.files, others: self.others, markdown: self.markdown, tree: self.tree }
    }
}

/// The source files of `collect`.
pub fn collect_files(root: &Path, config: &Config) -> Result<Vec<SourceFile>, Error> {
    collect(root, config).map(|c| c.files)
}

/// A directory below the root that holds a `.git` of its own (a directory, or
/// a worktree's or submodule's file) is another repository: an agent's
/// worktree under `.claude/worktrees` is a whole copy of this one, and a
/// submodule's code is not this repository's. Git does not descend into one
/// either.
fn another_repository(dir: &Path) -> bool {
    dir.join(".git").symlink_metadata().is_ok()
}

/// Collect `(abs, rel)` of every file under `dir`. Symlinks are
/// not followed, to a directory or a file: a link can point out of the
/// repository, and what it points at is not the repository's code.
fn walk(dir: &Path, prefix: &str, out: &mut Vec<(PathBuf, String)>) -> Result<(), Error> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if denied(&e) => return Ok(()),
        Err(e) => return Err(io_error(dir, &e)),
    };
    let mut list = Vec::new();
    for entry in entries {
        list.push(entry.map_err(|e| io_error(dir, &e))?);
    }
    list.sort_by_key(std::fs::DirEntry::file_name);
    for entry in list {
        // A name that is not UTF-8 cannot be written as a finding's path.
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else { continue };
        let rel = if prefix.is_empty() { name.clone() } else { format!("{prefix}/{name}") };
        let kind = entry.file_type().map_err(|e| io_error(&entry.path(), &e))?;
        if kind.is_dir() && walked(&name, &entry.path()) {
            walk(&entry.path(), &rel, out)?;
        } else if kind.is_file() {
            out.push((entry.path(), rel));
        }
    }
    Ok(())
}

/// The file's text, or None when it is too large, not UTF-8, or not ours to read.
fn read_source(abs: &Path) -> Result<Option<String>, Error> {
    let size = match std::fs::metadata(abs) {
        Ok(meta) => meta.len(),
        Err(e) if denied(&e) => return Ok(None),
        Err(e) => return Err(io_error(abs, &e)),
    };
    if size > MAX_BYTES {
        return Ok(None);
    }
    match std::fs::read(abs) {
        // Not text: a check that read it would be guessing at what it says.
        Ok(bytes) => Ok(String::from_utf8(bytes).ok()),
        Err(e) if denied(&e) => Ok(None),
        Err(e) => Err(io_error(abs, &e)),
    }
}

#[cfg(test)]
mod tests {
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
        let r =
            repo(&[("src/a.ts", b"1"), ("scratch/b.ts", b"1"), ("scratch/notes.txt", b"x"), ("scratch/n.md", b"x")]);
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
}
