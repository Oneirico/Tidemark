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
    match String::from_utf8(bytes) {
        Ok(text) => Some(text),
        // A PDF's first NUL may come after what was sniffed (#229). The marker
        // alone excuses nothing: anyone can write it above a script.
        Err(e) if e.as_bytes().starts_with(PDF) => None,
        Err(e) => Some(String::from_utf8_lossy(e.as_bytes()).into_owned()),
    }
}

const PDF: &[u8] = b"%PDF-";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pdf_is_not_text_and_a_stray_byte_a_late_nul_or_the_marker_alone_hides_nothing() {
        let dir = std::env::temp_dir().join(format!("tidemark-reading-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let read = |bytes: &[u8]| {
            std::fs::write(dir.join("f"), bytes).unwrap();
            read_text(&dir, "f")
        };
        let hidden = "\u{202c}".as_bytes();
        let late_nul = [&b"x".repeat(9_000), hidden, b"\0"].concat();
        let pdf = read(&[b"%PDF-1.5\n%\xd0\xd4\xc5\xd8\n", late_nul.as_slice()].concat());
        let others =
            [read(&late_nul), read(&[b"%PDF-1.5\n", hidden].concat()), read(&[b"\xd0\n%PDF-1.5\n", hidden].concat())];
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(pdf, None);
        for text in others {
            assert!(text.is_some_and(|t| t.contains('\u{202c}')));
        }
    }
}
