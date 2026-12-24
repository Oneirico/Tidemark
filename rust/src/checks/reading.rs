//! Which file is read as text, by the engine and by a check that reads one.
use std::fs::File;
use std::io::Read;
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

/// How much of a file git reads to tell text from bytes, by a NUL in it.
const SNIFFED: u64 = 8_000;

/// The text of the file at `rel` under `root`, whatever it is called; none
/// when it cannot be read, is over `MAX_BYTES`, or is binary as git has it:
/// what a review shows as text. A byte that is not UTF-8 is replaced: one
/// stray byte must not hide the rest.
pub fn read_text(root: &Path, rel: &str) -> Option<String> {
    let mut file = File::open(root.join(rel)).ok()?;
    if file.metadata().ok()?.len() > MAX_BYTES {
        return None;
    }
    let mut bytes = Vec::new();
    // The start first: most of the bytes in a repository are its images'.
    file.by_ref().take(SNIFFED).read_to_end(&mut bytes).ok()?;
    if bytes.contains(&0) {
        return None;
    }
    file.read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8(bytes).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned()))
}
