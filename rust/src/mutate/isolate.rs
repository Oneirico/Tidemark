//! The copy mutants are planted in (#42). The first adopter's hand audit ran
//! mutators in parallel in one checkout; each saw the others' edits, and the
//! results could not be trusted. So: one throwaway copy per run, one mutant at
//! a time, and the original checkout is never opened for writing.
//!
//! Dependency directories are linked, not copied — a test needs its
//! node_modules, not a second gigabyte of it. `.git` is left out: a mutant run
//! has no business with history. A planted file is restored from the bytes
//! read before it was touched, and read back; any difference stops the run.
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::engine::Error;

#[cfg(test)]
mod tests;

pub const LINKED: &[&str] = &["node_modules", ".venv", "venv", ".tox", ".julia"];
const LEFT_OUT: &[&str] = &[".git"];

/// A throwaway copy of a repository, removed when dropped.
pub struct Isolated {
    pub dir: PathBuf,
    originals: HashMap<String, Vec<u8>>,
}

fn io(path: &Path, e: &std::io::Error) -> Error {
    Error::Io(format!("{}: {e}", path.display()))
}

/// A copy of `root` in a new directory of the system's temporary one; the
/// names in `link`, and `LINKED`, are linked rather than copied.
pub fn isolate(root: &Path, link: &[String]) -> Result<Isolated, Error> {
    let dir = fresh_dir()?;
    let mut linked: Vec<&str> = LINKED.to_vec();
    linked.extend(link.iter().map(String::as_str));
    // Owned before the copy: a copy that fails half way is removed too.
    let copy = Isolated { dir, originals: HashMap::new() };
    copy_tree(root, &copy.dir, &linked)?;
    Ok(copy)
}

/// A directory no one else has: created, not found, and readable by its owner only.
fn fresh_dir() -> Result<PathBuf, Error> {
    static N: AtomicU32 = AtomicU32::new(0);
    let base = std::env::temp_dir();
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let mut last = None;
    for _ in 0..16 {
        let n = N.fetch_add(1, Ordering::Relaxed);
        let dir = base.join(format!("tidemark-mutate-{}-{nanos}-{n}", std::process::id()));
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        match builder.create(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) => last = Some(io(&dir, &e)),
        }
    }
    Err(last.unwrap_or_else(|| Error::Io("no temporary directory".to_owned())))
}

fn copy_tree(from: &Path, to: &Path, linked: &[&str]) -> Result<(), Error> {
    std::fs::create_dir_all(to).map_err(|e| io(to, &e))?;
    for entry in std::fs::read_dir(from).map_err(|e| io(from, &e))? {
        let entry = entry.map_err(|e| io(from, &e))?;
        let name = entry.file_name();
        let (src, dst) = (entry.path(), to.join(&name));
        if LEFT_OUT.iter().any(|n| name == *n) {
            continue;
        }
        // The entry's own type: a link is never followed.
        let kind = entry.file_type().map_err(|e| io(&src, &e))?;
        if kind.is_symlink() {
            let target = std::fs::read_link(&src).map_err(|e| io(&src, &e))?;
            symlink(&target, &dst)?;
        } else if kind.is_dir() && linked.iter().any(|n| name == *n) {
            symlink(&src, &dst)?;
        } else if kind.is_dir() {
            copy_tree(&src, &dst, linked)?;
        } else if kind.is_file() {
            std::fs::copy(&src, &dst).map_err(|e| io(&src, &e))?;
        }
    }
    Ok(())
}

#[cfg(unix)]
fn symlink(target: &Path, at: &Path) -> Result<(), Error> {
    std::os::unix::fs::symlink(target, at).map_err(|e| io(at, &e))
}

#[cfg(windows)]
fn symlink(target: &Path, at: &Path) -> Result<(), Error> {
    let made = if target.is_dir() {
        std::os::windows::fs::symlink_dir(target, at)
    } else {
        std::os::windows::fs::symlink_file(target, at)
    };
    made.map_err(|e| io(at, &e))
}

impl Isolated {
    /// Write `text` over `rel` in the copy, keeping the bytes it had.
    pub fn plant(&mut self, rel: &str, text: &str) -> Result<(), Error> {
        let abs = self.dir.join(rel);
        // A file reached through a link is the original checkout's.
        let mut at = abs.as_path();
        while at != self.dir {
            if std::fs::symlink_metadata(at).is_ok_and(|m| m.file_type().is_symlink()) {
                return Err(Error::Io(format!("{rel} is a link into the original checkout; it will not be written")));
            }
            let Some(parent) = at.parent() else { break };
            at = parent;
        }
        if !self.originals.contains_key(rel) {
            let was = std::fs::read(&abs).map_err(|e| io(&abs, &e))?;
            self.originals.insert(rel.to_owned(), was);
        }
        std::fs::write(&abs, text).map_err(|e| io(&abs, &e))
    }

    /// Put `rel` back as it was before the first `plant`, and prove it.
    pub fn restore(&self, rel: &str) -> Result<(), Error> {
        let Some(was) = self.originals.get(rel) else { return Ok(()) };
        let abs = self.dir.join(rel);
        let back = std::fs::write(&abs, was).and_then(|()| std::fs::read(&abs));
        match back {
            Ok(now) if now == *was => Ok(()),
            _ => Err(Error::Io(format!("{rel} did not restore byte for byte; the run stops"))),
        }
    }
}

impl Drop for Isolated {
    fn drop(&mut self) {
        // Links are removed, never followed: what they point at stays.
        if let Err(e) = std::fs::remove_dir_all(&self.dir) {
            eprintln!("tidemark: the copy at {} was not removed: {e}", self.dir.display());
        }
    }
}
