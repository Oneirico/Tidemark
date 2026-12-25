//! Read-only git, for judging against a commit (#51), the files an edit
//! touched (#52), how often a file changed since then (#53) and which files
//! change together (#147). Reached only from the CLI.
//!
//! Only object reads — `rev-parse`, `symbolic-ref` of one name, `ls-tree`, `cat-file`, `log`, `ls-files`,
//! and `hash-object --no-filters` without `-w` — never a diff of the working
//! tree or the index: that would run the repository's clean filters, textconv
//! drivers and fsmonitor, which are programs the repository names. Which files
//! changed is decided here, by hashing them as git would and comparing the
//! ids with the commit's tree. Nothing here writes to `.git`.
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};

mod exec;
mod history;
mod lfs;
mod sha256;

use crate::checks::lfs::POINTER_BYTES;
use exec::git;
pub use history::{
    Commit, Dated, Touch, blobs, commits_of, dated_touches, file_times, touches_in_window, touches_since,
};

/// A git problem, said plainly: not a repository, not a commit, git missing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitError(pub String);

impl fmt::Display for GitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for GitError {}

/// A blob this large is not source Tidemark reads (the engine skips it too).
pub const MAX_BYTES: u64 = 1024 * 1024;

/// One entry of a tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Blob {
    pub mode: String,
    pub oid: String,
    pub size: u64,
}

impl Blob {
    /// A plain file: not a symlink, not a submodule.
    pub fn regular(&self) -> bool {
        self.mode == "100644" || self.mode == "100755"
    }
}

fn text(bytes: Vec<u8>) -> Result<String, GitError> {
    String::from_utf8(bytes).map_err(|_| GitError("git printed something that is not UTF-8".to_owned()))
}

/// Where `root` sits inside its repository ("" at the top, else ending in `/`).
pub fn prefix_of(root: &Path) -> Result<String, GitError> {
    match git(root, &["rev-parse", "--show-prefix"], None) {
        Ok(out) => Ok(text(out)?.trim_end_matches('\n').to_owned()),
        Err(e) => Err(GitError(format!("{} is not inside a git repository ({e})", root.display()))),
    }
}

/// The `.git` that every worktree of `root`'s repository shares, links resolved.
pub fn common_dir(root: &Path) -> Result<PathBuf, GitError> {
    let said = text(git(root, &["rev-parse", "--git-common-dir"], None)?)?;
    // Relative to `root` in the main checkout, absolute in a worktree.
    let dir = root.join(said.trim_end_matches(['\r', '\n']));
    dir.canonicalize().map_err(|e| GitError(format!("{}: {e}", dir.display())))
}

/// A name a person may give for a commit: a ref, an id, `HEAD~2`. Refused
/// before git sees it: an option (`-x`), whitespace, a control character, or
/// something too long to be a name.
pub fn valid_ref(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 256
        && !name.starts_with('-')
        && !name.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// The full commit id `name` names.
pub fn resolve_commit(root: &Path, name: &str) -> Result<String, GitError> {
    let refused = || GitError(format!("\"{name}\" is not a commit in this repository"));
    if !valid_ref(name) {
        return Err(refused());
    }
    let spec = format!("{name}^{{commit}}");
    let out =
        git(root, &["rev-parse", "--verify", "--quiet", "--end-of-options", &spec], None).map_err(|_| refused())?;
    let id = text(out)?.trim().to_owned();
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(refused());
    }
    Ok(id)
}

/// Whether HEAD is on a branch that has no commit yet (#215): a new
/// repository, or an orphan branch. Not one whose commit is missing: a branch
/// that names one has a commit, found or not.
pub fn unborn(root: &Path) -> bool {
    let answers = |args: &[&str]| git(root, args, None).is_ok();
    answers(&["symbolic-ref", "--quiet", "HEAD"]) && !answers(&["rev-parse", "--verify", "--quiet", "HEAD"])
}

/// `ls-tree -r -z --long`: path → blob, for blob entries only.
fn parse_tree(listing: &str) -> BTreeMap<String, Blob> {
    let mut out = BTreeMap::new();
    for entry in listing.split('\0') {
        let Some((head, path)) = entry.split_once('\t') else { continue };
        let mut fields = head.split_whitespace();
        let (Some(mode), Some(kind), Some(oid), Some(size)) =
            (fields.next(), fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        if kind != "blob" || path.is_empty() {
            continue;
        }
        let blob = Blob { mode: mode.to_owned(), oid: oid.to_owned(), size: size.parse().unwrap_or(0) };
        out.insert(path.to_owned(), blob);
    }
    out
}

/// Every blob under `root` at `commit`, by path relative to `root`.
pub fn tree_of(root: &Path, commit: &str) -> Result<BTreeMap<String, Blob>, GitError> {
    let spec = format!("{commit}:{}", prefix_of(root)?);
    // `--full-tree`: the tree named is already root's; without it ls-tree also
    // filters by the working directory's prefix, and a subdirectory lists nothing.
    let out = git(root, &["ls-tree", "--full-tree", "-r", "-z", "--long", &spec], None)?;
    Ok(parse_tree(&text(out)?))
}

/// The files git tracks or would track under root, relative to it — not what
/// `.gitignore` or `.git/info/exclude` excludes, which a build writes and an
/// old tree never has. A tracked file is listed though its folder is ignored.
/// Reads the index and walks the directory; never refreshes or writes.
pub fn work_files(root: &Path) -> Result<BTreeSet<String>, GitError> {
    // `core.excludesFile` is the person's own list, not the repository's: with
    // it a checkout and CI's clone would read different files (#123).
    let args = ["-c", "core.excludesFile=/dev/null", "ls-files", "-z", "--cached", "--others", "--exclude-standard"];
    let out = git(root, &args, None)?;
    Ok(text(out)?.split('\0').filter(|p| !p.is_empty()).map(str::to_owned).collect())
}

/// `work_files` in a git repository; `None` outside one, where a run reads
/// every file it finds (#123).
pub fn repository_files(root: &Path) -> Result<Option<BTreeSet<String>>, GitError> {
    if prefix_of(root).is_err() {
        return Ok(None);
    }
    work_files(root).map(Some)
}

/// Of `candidates` (relative to root), those that differ from `commit` or are
/// not in it. One missing from the working tree is not changed: there is
/// nothing to check. One over `MAX_BYTES` is not read: the engine skips it.
pub fn changed_since(root: &Path, commit: &str, candidates: &BTreeSet<String>) -> Result<BTreeSet<String>, GitError> {
    let tree = tree_of(root, commit)?;
    let mut changed = BTreeSet::new();
    let mut hash = Vec::new();
    for rel in candidates {
        match compare(root, rel, tree.get(rel)) {
            Compared::Changed => {
                changed.insert(rel.clone());
            }
            Compared::Hash(was) => hash.push((rel, was)),
            Compared::Skip => {}
        }
    }
    unfetch(root, &tree, &mut changed)?;
    if hash.is_empty() {
        return Ok(changed);
    }
    // Paths given on stdin are relative to the top of the repository.
    let prefix = prefix_of(root)?;
    let input: String = hash.iter().map(|(rel, _)| format!("{prefix}{rel}\n")).collect();
    let out = text(git(root, &["hash-object", "--no-filters", "--stdin-paths"], Some(input.into_bytes()))?)?;
    let mut ids = out.lines();
    let differ = hash.into_iter().filter(|(_, was)| ids.next() != Some(was.oid.as_str()));
    changed.extend(differ.map(|(rel, _)| rel.clone()));
    Ok(changed)
}

/// Takes out of `changed` the files kept in Git LFS whose content is the one
/// the commit points to (#211): git holds the pointer, the disk the content.
fn unfetch(root: &Path, tree: &BTreeMap<String, Blob>, changed: &mut BTreeSet<String>) -> Result<(), GitError> {
    let may = |b: &&Blob| b.regular() && b.size < POINTER_BYTES;
    let oids: BTreeSet<&str> =
        changed.iter().filter_map(|rel| tree.get(rel)).filter(may).map(|b| b.oid.as_str()).collect();
    if oids.is_empty() {
        return Ok(());
    }
    let held = blobs(root, &oids.into_iter().collect::<Vec<_>>())?;
    changed.retain(|rel| {
        let was = tree.get(rel).and_then(|b| held.get(&b.oid));
        !was.is_some_and(|was| lfs::same(&root.join(rel), was))
    });
    Ok(())
}

/// What one candidate needs before it is known changed or not.
enum Compared<'a> {
    Changed,
    /// Same size as the blob: only its id can tell.
    Hash(&'a Blob),
    Skip,
}

fn compare<'a>(root: &Path, rel: &str, was: Option<&'a Blob>) -> Compared<'a> {
    let Some(was) = was else { return Compared::Changed };
    let Ok(meta) = std::fs::symlink_metadata(root.join(rel)) else { return Compared::Skip };
    if !meta.is_file() || meta.len() > MAX_BYTES {
        return Compared::Skip;
    }
    // `--stdin-paths` reads lines and unquotes one that starts with a quote:
    // such a path cannot be named to it, so it counts as changed.
    let unnameable = rel.contains('\n') || rel.starts_with('"');
    if unnameable || meta.len() != was.size { Compared::Changed } else { Compared::Hash(was) }
}

/// `cat-file --batch` output for `blobs`, in order: each `<oid> <type> <size>\n<bytes>\n`.
fn parse_batch(out: &[u8], paths: &[&String]) -> Result<BTreeMap<String, Vec<u8>>, GitError> {
    let bad = || GitError("git cat-file printed something unexpected".to_owned());
    let mut files = BTreeMap::new();
    let mut rest = out;
    for path in paths {
        let nl = rest.iter().position(|&b| b == b'\n').ok_or_else(bad)?;
        let header = std::str::from_utf8(rest.get(..nl).ok_or_else(bad)?).map_err(|_| bad())?;
        let size: usize = header.split(' ').nth(2).and_then(|s| s.parse().ok()).ok_or_else(bad)?;
        let body = rest.get(nl + 1..nl + 1 + size).ok_or_else(bad)?;
        files.insert((*path).clone(), body.to_vec());
        rest = rest.get(nl + 1 + size + 1..).unwrap_or_default();
    }
    Ok(files)
}

/// `root`'s files as they were at `commit`, by path relative to root:
/// regular files only (no symlinks, no submodules), none over `MAX_BYTES`. A
/// Git LFS pointer is its content, when that was fetched (#211).
pub fn read_tree(root: &Path, commit: &str) -> Result<BTreeMap<String, Vec<u8>>, GitError> {
    let blobs: Vec<(String, Blob)> =
        tree_of(root, commit)?.into_iter().filter(|(_, b)| b.regular() && b.size <= MAX_BYTES).collect();
    if blobs.is_empty() {
        return Ok(BTreeMap::new());
    }
    let input: String = blobs.iter().map(|(_, b)| format!("{}\n", b.oid)).collect();
    let out = git(root, &["cat-file", "--batch"], Some(input.into_bytes()))?;
    let paths: Vec<&String> = blobs.iter().map(|(p, _)| p).collect();
    let mut files = parse_batch(&out, &paths)?;
    lfs::fill(root, &mut files);
    Ok(files)
}

/// `log -z --format=%x01 --name-only`: per commit, each path once.
fn parse_log(log: &str) -> BTreeMap<String, u32> {
    let mut counts: BTreeMap<String, u32> = BTreeMap::new();
    for chunk in log.split('\u{1}') {
        let paths: BTreeSet<&str> =
            chunk.split('\0').map(|p| p.trim_start_matches('\n')).filter(|p| !p.is_empty()).collect();
        for p in paths {
            *counts.entry(p.to_owned()).or_default() += 1;
        }
    }
    counts
}

/// How many commits in `commit..HEAD` touched each file under root.
pub fn commits_per_file(root: &Path, commit: &str) -> Result<BTreeMap<String, u32>, GitError> {
    let range = format!("{commit}..HEAD");
    let args = [
        "log",
        "-z",
        "--no-renames",
        "--no-ext-diff",
        "--no-textconv",
        "--relative",
        "--format=%x01",
        "--name-only",
        &range,
        "--",
        ".",
    ];
    Ok(parse_log(&text(git(root, &args, None)?)?))
}

/// How many of `commits` touched each file.
pub fn per_file(commits: &[Commit]) -> BTreeMap<String, u32> {
    let mut counts: BTreeMap<String, u32> = BTreeMap::new();
    for path in commits.iter().flat_map(BTreeMap::keys) {
        *counts.entry(path.clone()).or_default() += 1;
    }
    counts
}

/// Whether the clone was cut off at some depth: its oldest commits then
/// stand without their parents, and each looks as if it added every file.
pub fn is_shallow(root: &Path) -> Result<bool, GitError> {
    Ok(text(git(root, &["rev-parse", "--is-shallow-repository"], None)?)?.trim() == "true")
}

/// `log --format=%H %ct`: each commit id with its committer time.
fn parse_times_listing(listing: &str) -> Vec<(&str, i64)> {
    listing
        .lines()
        .filter_map(|l| l.split_once(' '))
        .filter_map(|(id, t)| Some((id, t.trim().parse().ok()?)))
        .filter(|(id, _)| !id.is_empty() && id.bytes().all(|b| b.is_ascii_hexdigit()))
        .collect()
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_lfs;
