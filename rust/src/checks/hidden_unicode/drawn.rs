//! The few invisible characters that are part of something a reader sees, or
//! of a file format, and so hide nothing (#154).
use std::sync::LazyLock;

use regex::Regex;

/// The flags of England, Scotland and Wales, the only ones an emoji font draws
/// from tag characters. Any other sequence shows a black flag and hides the rest.
const FLAGS: [&str; 3] = [
    "\u{1f3f4}\u{e0067}\u{e0062}\u{e0065}\u{e006e}\u{e0067}\u{e007f}",
    "\u{1f3f4}\u{e0067}\u{e0062}\u{e0073}\u{e0063}\u{e0074}\u{e007f}",
    "\u{1f3f4}\u{e0067}\u{e0062}\u{e0077}\u{e006c}\u{e0073}\u{e007f}",
];

static EMOJI: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^[\p{Extended_Pictographic}\p{Emoji_Modifier}\x{FE0F}]").ok());

/// Whether the invisible `c` at byte `at` of `text` joins two emoji into one,
/// or is a byte-order mark where a format asks for it.
pub fn joins_or_marks(text: &str, at: usize, c: char) -> bool {
    let before = text.get(..at).unwrap_or_default();
    match c {
        // Opening the file it is an encoding marker. An XMP packet, which
        // drawing programs leave in an SVG, opens with one by its standard.
        '\u{feff}' => at == 0 || ["<?xpacket begin=\"", "<?xpacket begin='"].iter().any(|p| before.ends_with(p)),
        '\u{200d}' => joins_emoji(before, text.get(at + c.len_utf8()..).unwrap_or_default()),
        _ => false,
    }
}

fn joins_emoji(before: &str, after: &str) -> bool {
    let emoji = |s: &str| EMOJI.as_ref().is_some_and(|re| re.is_match(s));
    let last = before.char_indices().next_back().and_then(|(i, _)| before.get(i..));
    emoji(after) && last.is_some_and(emoji)
}

/// Whether the tag character at byte `at` spells one of `FLAGS`.
pub fn in_flag(text: &str, at: usize) -> bool {
    FLAGS.iter().any(|flag| {
        flag.char_indices().skip(1).any(|(i, _)| {
            at.checked_sub(i).and_then(|start| text.get(start..)).is_some_and(|from| from.starts_with(flag))
        })
    })
}
