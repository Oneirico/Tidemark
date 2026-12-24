//! Which file is read as text, by the engine and by a check that reads one.
use std::path::Path;
use std::time::Duration;

/// A file larger than this is generated or bundled, not maintained by hand:
/// neither the engine nor a check reads it.
pub const MAX_BYTES: u64 = 1024 * 1024;

/// How long one file may take to parse before it is reported, not trusted.
pub const PARSE_BUDGET: Duration = Duration::from_millis(2_000);

/// The text of the file at `rel` under `root`; none when it cannot be read,
/// is not UTF-8, or is over `MAX_BYTES`.
pub fn read_small(root: &Path, rel: &str) -> Option<String> {
    let path = root.join(rel);
    let small = std::fs::metadata(&path).is_ok_and(|m| m.len() <= MAX_BYTES);
    small.then(|| std::fs::read_to_string(&path).ok()).flatten()
}
