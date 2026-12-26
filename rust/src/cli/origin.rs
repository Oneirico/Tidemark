//! What a report says of where it came from (#194), for a program that keeps
//! it as a fact: the commit read, and a root that is the same on every
//! machine. Two checkouts of one commit then give the same bytes.
use std::path::Path;

use crate::git;

pub(super) struct Origin {
    /// The root's path inside its repository, `.` at its top and outside one:
    /// never the checkout's path on this machine.
    pub root: String,
    /// `HEAD`'s full id; `None` outside a repository or before its first
    /// commit. The files read are the working tree's, which may differ.
    pub commit: Option<String>,
}

pub(super) fn origin_of(root: &Path) -> Origin {
    let inside = git::prefix_of(root).unwrap_or_default();
    let inside = inside.trim_end_matches('/');
    Origin {
        root: if inside.is_empty() { ".".to_owned() } else { inside.to_owned() },
        commit: git::resolve_commit(root, "HEAD").ok(),
    }
}
