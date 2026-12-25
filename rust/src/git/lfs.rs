//! What a commit holds of a file kept in Git LFS (#211): a pointer, whether or
//! not the content was fetched into the working tree. Held against the
//! pointer, a fetched file would look changed on every run and all its
//! findings new. Git LFS itself is never run: its content is looked for where
//! it would be, and believed only when it is what the pointer names.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::sha256::sha256;
use super::{MAX_BYTES, common_dir};
use crate::checks::lfs::{POINTER_BYTES, Pointer, pointer};

fn pointer_in(bytes: &[u8]) -> Option<Pointer> {
    pointer(std::str::from_utf8(bytes).ok()?)
}

/// The content `named` stands for, if the file at `path` holds it.
fn content(path: &Path, named: &Pointer) -> Option<Vec<u8>> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.len() != named.size || named.size > MAX_BYTES {
        return None;
    }
    std::fs::read(path).ok().filter(|bytes| sha256(bytes) == named.sha256)
}

/// Whether the file at `path` is a pointer too: its content was not fetched.
fn still_pointer(path: &Path) -> bool {
    let small = std::fs::symlink_metadata(path).is_ok_and(|m| m.is_file() && m.len() < POINTER_BYTES);
    small && std::fs::read(path).is_ok_and(|now| pointer_in(&now).is_some())
}

/// Whether the file at `path` is what the commit's `blob` points to.
pub fn same(path: &Path, blob: &[u8]) -> bool {
    pointer_in(blob).is_some_and(|named| content(path, &named).is_some())
}

/// Puts the content in place of each pointer among a commit's `blobs` whose
/// file was fetched here: from the working tree when it has not changed, else
/// from what Git LFS keeps beside git's objects. The rest stay pointers, which
/// no check reads.
pub fn fill(root: &Path, blobs: &mut BTreeMap<String, Vec<u8>>) {
    let mut store: Option<Option<PathBuf>> = None;
    for (rel, blob) in blobs {
        let Some(named) = pointer_in(blob) else { continue };
        let here = root.join(rel);
        // Not fetched, so not read today: read then only, its tests and
        // findings would look like ones that are gone.
        if still_pointer(&here) {
            continue;
        }
        let found = content(&here, &named).or_else(|| {
            let kept = store.get_or_insert_with(|| common_dir(root).ok().map(|git| git.join("lfs/objects")));
            let hash = &named.sha256;
            content(&kept.as_ref()?.join(hash.get(..2)?).join(hash.get(2..4)?).join(hash), &named)
        });
        if let Some(found) = found {
            *blob = found;
        }
    }
}
