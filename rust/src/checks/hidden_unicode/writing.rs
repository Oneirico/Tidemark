//! When an invisible character is part of how a text is written, and so hides
//! nothing (#154). Decided from the translation catalogues of public projects
//! (the trial is in the pull request), by ranges of code points: which side of
//! a character a letter of such a script is on is all that is asked.
use std::sync::LazyLock;

use regex::Regex;

/// The scripts whose letters join, stack or break lines by an invisible
/// character: Arabic to the scripts of India, Tibetan, Burmese, Khmer,
/// Mongolian and Javanese, and Chinese, Japanese and Korean, which write no
/// spaces to break a line at. Not Latin, Greek or Cyrillic, nor the emoji.
const SCRIPTS: &[(u32, u32)] = &[
    (0x0600, 0x109f), // Arabic, Syriac, the scripts of India, Thai, Lao, Tibetan, Burmese
    (0x1780, 0x1cff), // Khmer, Mongolian, Tai, Balinese
    (0x2e80, 0x9fff), // Chinese, Japanese
    (0xa800, 0xabff), // Javanese, Cham, Tai Viet, Meetei Mayek
    (0xac00, 0xd7ff), // Korean
    (0xf900, 0xfaff),
    (0xfb50, 0xfdff),   // Arabic, as presented
    (0xfe70, 0xfefc),   // the same, short of the byte-order mark
    (0x10800, 0x11fff), // Rohingya, Brahmi, Chakma and their like
    (0x1e900, 0x1e95f), // Adlam
    (0x20000, 0x3ffff),
];

/// The scripts written from right to left.
const RIGHT_TO_LEFT: &[(u32, u32)] =
    &[(0x0590, 0x08ff), (0xfb1d, 0xfdff), (0xfe70, 0xfefc), (0x10800, 0x10fff), (0x1e800, 0x1efff)];

/// More than this many in a row is not typing: it can spell something.
const RUN: usize = 3;

/// The flags of England, Scotland and Wales, the only ones an emoji font draws
/// from tag characters. Any other sequence shows a black flag and hides the rest.
const FLAGS: [&str; 3] = [
    "\u{1f3f4}\u{e0067}\u{e0062}\u{e0065}\u{e006e}\u{e0067}\u{e007f}",
    "\u{1f3f4}\u{e0067}\u{e0062}\u{e0073}\u{e0063}\u{e0074}\u{e007f}",
    "\u{1f3f4}\u{e0067}\u{e0062}\u{e0077}\u{e006c}\u{e0073}\u{e007f}",
];

static EMOJI: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^[\p{Extended_Pictographic}\p{Emoji_Modifier}\x{FE0F}]").ok());

fn within(c: char, ranges: &[(u32, u32)]) -> bool {
    let cp = u32::from(c);
    ranges.iter().any(|(from, to)| (*from..=*to).contains(&cp))
}

fn invisible(c: &char) -> bool {
    matches!(u32::from(*c), 0x200b..=0x200d | 0x2060 | 0x180e | 0xfeff)
}

/// Whether the writing around the invisible `c` at byte `at` of `text` needs it.
pub fn needs(text: &str, at: usize, c: char) -> bool {
    let before = text.get(..at).unwrap_or_default();
    let after = text.get(at + c.len_utf8()..).unwrap_or_default();
    let next = after.chars().next();
    match c {
        // A byte-order mark is no script's. An XMP packet, which drawing
        // programs leave in an SVG, opens with one by its standard.
        '\u{feff}' => ["<?xpacket begin=\"", "<?xpacket begin='"].iter().any(|p| before.ends_with(p)),
        '\u{200d}' if joins_emoji(before, after) => true,
        // A hyphen a line must not break after: Finnish `IP-osoite`.
        '\u{2060}' if before.ends_with(['-', '–']) && next.is_some_and(char::is_alphanumeric) => true,
        // An accent kept apart from its letter, as Tyap is typed.
        '\u{200c}' if next.is_some_and(|n| ('\u{300}'..='\u{36f}').contains(&n)) => true,
        _ => beside_a_letter(before, after),
    }
}

fn joins_emoji(before: &str, after: &str) -> bool {
    let emoji = |s: &str| EMOJI.as_ref().is_some_and(|re| re.is_match(s));
    let last = before.char_indices().next_back().and_then(|(i, _)| before.get(i..));
    emoji(after) && last.is_some_and(emoji)
}

/// Whether a letter of `SCRIPTS` is close by on either side, past at most
/// `RUN` such characters in a row: Khmer is typed with two or three.
fn beside_a_letter(before: &str, after: &str) -> bool {
    let back = before.chars().rev().take(RUN).take_while(invisible).count();
    let on = after.chars().take(RUN).take_while(invisible).count();
    back + on < RUN && (close(before.chars().rev().skip(back)) || close(after.chars().skip(on)))
}

/// Whether the first letter is one of `SCRIPTS`, with at most two characters
/// that are no letter before it: a quote, a bracket, the space after a stop.
fn close(chars: impl Iterator<Item = char>) -> bool {
    let first = chars.take(3).find(|c| within(*c, SCRIPTS) || c.is_alphabetic() || *c == '\n');
    first.is_some_and(|c| within(c, SCRIPTS))
}

/// Whether the tag character at byte `at` spells one of `FLAGS`.
pub fn in_flag(text: &str, at: usize) -> bool {
    FLAGS.iter().any(|flag| {
        flag.char_indices().skip(1).any(|(i, _)| {
            at.checked_sub(i).and_then(|start| text.get(start..)).is_some_and(|from| from.starts_with(flag))
        })
    })
}

/// Whether `text` is written from right to left: one letter in twenty or more
/// is. The keys, tags and source strings of a catalogue are Latin: those
/// tried held from one in ten to seven in ten, and code with some Arabic in
/// it at most one in fifty.
pub fn right_to_left(text: &str) -> bool {
    let (mut all, mut rtl) = (0u64, 0u64);
    for c in text.chars().filter(|c| c.is_alphabetic()) {
        all += 1;
        rtl += u64::from(within(c, RIGHT_TO_LEFT));
    }
    rtl > 0 && rtl.saturating_mul(20) >= all
}

/// Whether `c` turns the letters after it round, whatever they are (U+202D,
/// U+202E). The other controls only place a run of text among its neighbours.
pub fn overrides(c: char) -> bool {
    matches!(c, '\u{202d}' | '\u{202e}')
}
