//! STUB (engine-files agent). A small glob: `**` crosses directories, `*` and
//! `?` do not; a glob with no slash matches a basename anywhere.

/// Whether repository-relative `path` (forward slashes) matches any of `globs`.
pub fn matches_any(_path: &str, _globs: &[String]) -> bool {
    false
}
