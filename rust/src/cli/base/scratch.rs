//! Where an old tree's other files lie while it is judged. The source files
//! are run from memory; a few checks still read the rest by path under the
//! run's root (an `.env.example`, a CI workflow, an agent instruction file),
//! so those are written to a private folder, deleted when the run is done.
use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::engine::Error;
use crate::lang;

pub(in crate::cli) struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        // Too late to fail the run; not too late to say what was left behind.
        if let Err(e) = std::fs::remove_dir_all(&self.0) {
            eprintln!("tidemark: could not remove {}: {e}", self.0.display());
        }
    }
}

fn io(path: &Path, e: &std::io::Error) -> Error {
    Error::Io(format!("{}: {e}", path.display()))
}

/// A path git could hold that would land outside the folder, or in a `.git`.
fn safe(rel: &str) -> bool {
    let path = Path::new(rel);
    path.components().all(|c| matches!(c, Component::Normal(n) if n != ".git"))
}

impl Scratch {
    pub(in crate::cli) fn new() -> Result<Scratch, Error> {
        static N: AtomicU32 = AtomicU32::new(0);
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let name = format!("tidemark-base-{}-{nanos}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed));
        let dir = std::env::temp_dir().join(name);
        // `create_dir`, not `_all`: a folder already there is someone else's.
        std::fs::create_dir(&dir).map_err(|e| io(&dir, &e))?;
        let scratch = Scratch(dir);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::Permissions::from_mode(0o700);
            std::fs::set_permissions(&scratch.0, mode).map_err(|e| io(&scratch.0, &e))?;
        }
        Ok(scratch)
    }

    pub(in crate::cli) fn path(&self) -> &Path {
        &self.0
    }

    /// Writes every blob no language pack reads; returns how many.
    pub(in crate::cli) fn write_others(&self, blobs: &BTreeMap<String, Vec<u8>>) -> Result<usize, Error> {
        let mut n = 0;
        for (rel, bytes) in blobs.iter().filter(|(rel, _)| lang::pack_of(rel).is_none() && safe(rel)) {
            let path = self.0.join(rel);
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir).map_err(|e| io(dir, &e))?;
            }
            std::fs::write(&path, bytes).map_err(|e| io(&path, &e))?;
            n += 1;
        }
        Ok(n)
    }
}
