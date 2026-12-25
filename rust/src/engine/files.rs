//! Which files a run looks at, read once: every check shares the result.
use std::collections::{BTreeMap, BTreeSet};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::checks::context::{DocFile, MAX_BYTES, SourceFile, StyleFile};
use crate::checks::documents::is_markdown;
use crate::checks::finding::Scope;
use crate::checks::glob::matches_any;
use crate::checks::lfs::pointer;
use crate::checks::parallel;
use crate::engine::Error;
use crate::engine::config::Config;
use crate::lang;
use crate::lang::stylesheet::is_stylesheet;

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

/// Whether the config's `enter` (#113) takes the walk into `rel`, a folder it
/// skips by default: a source module may be called `coverage` or `build`. A
/// glob names the folder itself, segment by segment; `**` never stands for
/// it, so a `node_modules` beneath a path that is entered is still skipped.
fn entered(rel: &str, enter: &[String]) -> bool {
    let dir: Vec<&str> = rel.split('/').collect();
    enter.iter().any(|g| {
        // As `exclude`: a glob with no slash names a folder anywhere.
        let glob = if g.contains('/') { g.clone() } else { format!("**/{g}") };
        reaches(&dir, &glob.split('/').collect::<Vec<_>>())
    })
}

/// Whether `glob`, segment by segment, names the folder `dir` or a path
/// beneath it, its last segment matched by one that is not `**`.
fn reaches(dir: &[&str], glob: &[&str]) -> bool {
    let one = |name: &str, segment: &str| matches_any(name, &[segment.to_owned()]);
    match (dir, glob) {
        ([], _) | (_, []) => false,
        (_, ["**", rest @ ..]) => reaches(dir, rest) || matches!(dir, [_, deeper @ ..] if reaches(deeper, glob)),
        ([name], [segment, ..]) => one(name, segment),
        ([name, deeper @ ..], [segment, rest @ ..]) => one(name, segment) && reaches(deeper, rest),
    }
}

/// Whether the walk descends into `dir`, at `rel`, given the config's `enter`.
fn walked_at(name: &str, rel: &str, dir: &Path, enter: &[String]) -> bool {
    (!always_skipped(name) || entered(rel, enter)) && !another_repository(dir)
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
    /// The stylesheets, read, sorted by `rel`: among `others`, but for the
    /// components, which are among `files`.
    pub stylesheets: Vec<StyleFile>,
    /// Every file found, excluded or not, by `rel`, sorted: what is in the
    /// tree, for a check that asks whether a path a document names exists.
    pub tree: Vec<String>,
    /// The folders the walk did not enter (`vendor`, `target`, another
    /// repository), by `rel`, sorted: what is under one is there, unread.
    pub skipped: Vec<String>,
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
    let (mut found, mut skipped) = (Vec::new(), Vec::new());
    walk(root, "", &config.enter, &mut found, &mut skipped)?;
    found.retain(|(_, rel)| within.is_none_or(|w| w.contains(rel)));
    let mut sort = Sorter::new(config);
    found.retain(|(_, rel)| sort.wants(rel));
    let texts = parallel::map(&found, 32, workers, |(abs, _)| read_source(abs));
    for ((abs, rel), text) in found.into_iter().zip(texts) {
        sort.add(abs, rel, text?);
    }
    skipped.sort();
    Ok(Collected { skipped, ..sort.done() })
}

/// The same as `collect`, over files held in memory (a commit's tree, #51):
/// `blobs` by path relative to `root`, which is only where they would be.
/// The directories a walk skips are skipped here too.
pub fn collect_blobs(root: &Path, blobs: &BTreeMap<String, Vec<u8>>, config: &Config) -> Collected {
    let mut sort = Sorter::new(config);
    let mut skipped = BTreeSet::new();
    for (rel, bytes) in blobs {
        if let Some(dir) = skipped_dir(rel, &config.enter) {
            skipped.insert(dir);
            continue;
        }
        if !sort.wants(rel) {
            continue;
        }
        let small = bytes.len() as u64 <= MAX_BYTES;
        let text = small.then(|| String::from_utf8(bytes.clone()).ok()).flatten();
        sort.add(root.join(rel), rel.clone(), text);
    }
    Collected { skipped: skipped.into_iter().collect(), ..sort.done() }
}

/// The outermost folder of `rel` a walk would not enter, if any.
fn skipped_dir(rel: &str, enter: &[String]) -> Option<String> {
    let parts: Vec<&str> = rel.split('/').collect();
    let dirs = parts.get(..parts.len().saturating_sub(1))?;
    (1..=dirs.len()).filter_map(|n| dirs.get(..n)).find_map(|path| {
        let name = path.last()?;
        let rel = path.join("/");
        (always_skipped(name) && !entered(&rel, enter)).then_some(rel)
    })
}

/// Sorts what a run found into source files and the rest.
struct Sorter<'a> {
    config: &'a Config,
    files: Vec<SourceFile>,
    others: Vec<String>,
    markdown: Vec<DocFile>,
    stylesheets: Vec<StyleFile>,
    tree: Vec<String>,
}

impl<'a> Sorter<'a> {
    fn new(config: &'a Config) -> Sorter<'a> {
        Sorter {
            config,
            files: Vec::new(),
            others: Vec::new(),
            markdown: Vec::new(),
            stylesheets: Vec::new(),
            tree: Vec::new(),
        }
    }

    /// A source file or stylesheet the config does not exclude, or any
    /// Markdown file: its text is wanted. Any other file it does not exclude is kept by path.
    fn wants(&mut self, rel: &str) -> bool {
        // `exclude` holds `docs/**` by default: it is about code, not documents.
        self.tree.push(rel.to_owned());
        let doc = is_markdown(rel);
        if matches_any(rel, &self.config.exclude) {
            return doc;
        }
        if lang::pack_of(rel).is_none() {
            self.others.push(rel.to_owned());
            return doc || is_stylesheet(rel);
        }
        true
    }

    /// `text`: None when too large, not UTF-8, or not ours to read. A Git LFS
    /// pointer is none of the file's text either (#211).
    fn add(&mut self, abs: PathBuf, rel: String, text: Option<String>) {
        let text = text.filter(|t| pointer(t).is_none());
        if is_markdown(&rel) {
            if let Some(text) = text {
                self.markdown.push(DocFile::new(rel, text));
            }
            return;
        }
        let Some(text) = text else { return };
        let config = self.config;
        let is_test = matches_any(&rel, &config.tests);
        let scope = if matches_any(&rel, &config.tooling) { Scope::Tooling } else { Scope::Runtime };
        // A component is both: its scripts are source, its styles a stylesheet.
        if is_stylesheet(&rel) {
            self.stylesheets.push(StyleFile::new(rel.clone(), is_test, scope, text.clone()));
        }
        if let Some(pack) = lang::pack_of(&rel) {
            self.files.push(SourceFile::new(abs, rel, pack, is_test, scope, text));
        }
    }

    fn done(mut self) -> Collected {
        // The walk is sorted per directory; `a-b/x` and `a/x` sort differently as
        // whole paths, and the contract is the whole path.
        self.files.sort_by(|a, b| a.rel.cmp(&b.rel));
        self.others.sort();
        self.markdown.sort_by(|a, b| a.rel.cmp(&b.rel));
        self.stylesheets.sort_by(|a, b| a.rel.cmp(&b.rel));
        self.tree.sort();
        Collected {
            files: self.files,
            others: self.others,
            markdown: self.markdown,
            stylesheets: self.stylesheets,
            tree: self.tree,
            skipped: Vec::new(),
        }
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
fn walk(
    dir: &Path,
    prefix: &str,
    enter: &[String],
    out: &mut Vec<(PathBuf, String)>,
    skipped: &mut Vec<String>,
) -> Result<(), Error> {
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
        if kind.is_dir() && walked_at(&name, &rel, &entry.path(), enter) {
            walk(&entry.path(), &rel, enter, out, skipped)?;
        } else if kind.is_dir() {
            skipped.push(rel);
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
mod tests;
