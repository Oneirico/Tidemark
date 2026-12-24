//! When an invisible character is part of how a text is written, and so hides
//! nothing (#154). Decided from the translation catalogues of public projects
//! (the trial is in the pull request), by ranges of code points: which side of
//! a character a letter of such a script is on is all that is asked.
use std::sync::LazyLock;

use regex::Regex;

/// The scripts whose letters join or stack, and are kept from it by a joiner
/// or a non-joiner: Arabic, Syriac, the scripts of India, Burmese, Khmer,
/// Mongolian and their like. Not Chinese, Japanese or Korean: the five beside
/// one in the trial were all left over from a translation tool.
const JOINED: &[(u32, u32)] = &[
    (0x0600, 0x0dff),
    (0x1000, 0x109f),
    (0x1780, 0x18af),
    (0x1a00, 0x1a1f),
    (0x1b00, 0x1cff),
    (0xa800, 0xabff),
    (0xfb50, 0xfdff),
    (0xfe70, 0xfefc),
    (0x10800, 0x11fff),
    (0x1e900, 0x1e95f),
];

/// The scripts that write no space between words and take a zero-width one:
/// Thai, Lao, Tibetan, Burmese, Khmer, the Tai scripts, Balinese, Javanese.
const SPACELESS: &[(u32, u32)] =
    &[(0x0e00, 0x109f), (0x1780, 0x17ff), (0x1950, 0x19ff), (0x1a00, 0x1aaf), (0x1b00, 0x1cff), (0xa980, 0xaadf)];

/// Chinese and Japanese, which break a line anywhere a word joiner does not stop it.
const IDEOGRAPHIC: &[(u32, u32)] = &[(0x2e80, 0x9fff), (0xf900, 0xfaff), (0x20000, 0x3ffff)];

const MONGOLIAN: &[(u32, u32)] = &[(0x1800, 0x18af)];

/// The scripts written from right to left.
const RIGHT_TO_LEFT: &[(u32, u32)] =
    &[(0x0590, 0x08ff), (0xfb1d, 0xfdff), (0xfe70, 0xfefc), (0x10800, 0x10fff), (0x1e800, 0x1efff)];

/// How far from the letter that needs it a character may be.
#[derive(Clone, Copy)]
pub struct Reach {
    /// This many such characters in a row; more can spell something.
    row: usize,
    /// The letter is one of the first this many characters past them.
    letter: usize,
}

/// Khmer is typed with two or three, and a quote or a bracket may come between.
pub const LOOSE: Reach = Reach { row: 3, letter: 3 };

/// What an agent is told may carry a message: one, against its letter.
pub const STRICT: Reach = Reach { row: 1, letter: 1 };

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
pub fn needs(text: &str, at: usize, c: char, reach: Reach) -> bool {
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
        '\u{200c}' | '\u{200d}' => beside(before, after, JOINED, reach),
        '\u{200b}' => beside(before, after, SPACELESS, reach),
        '\u{2060}' => beside(before, after, IDEOGRAPHIC, reach),
        '\u{180e}' => beside(before, after, MONGOLIAN, reach),
        _ => false,
    }
}

fn joins_emoji(before: &str, after: &str) -> bool {
    let emoji = |s: &str| EMOJI.as_ref().is_some_and(|re| re.is_match(s));
    let last = before.char_indices().next_back().and_then(|(i, _)| before.get(i..));
    emoji(after) && last.is_some_and(emoji)
}

/// Whether a letter of `scripts` is within `reach` on either side.
fn beside(before: &str, after: &str, scripts: &[(u32, u32)], reach: Reach) -> bool {
    let back = before.chars().rev().take(reach.row).take_while(invisible).count();
    let on = after.chars().take(reach.row).take_while(invisible).count();
    // The first letter there, whatever stands before it that is none.
    let close = |mut chars: std::iter::Take<&mut dyn Iterator<Item = char>>| {
        chars.find(|c| within(*c, scripts) || c.is_alphabetic() || *c == '\n').is_some_and(|c| within(c, scripts))
    };
    let (mut left, mut right) = (before.chars().rev().skip(back), after.chars().skip(on));
    let (left, right): (&mut dyn Iterator<Item = char>, &mut dyn Iterator<Item = char>) = (&mut left, &mut right);
    back + on < reach.row && (close(left.take(reach.letter)) || close(right.take(reach.letter)))
}

/// Whether the tag character at byte `at` spells one of `FLAGS`.
pub fn in_flag(text: &str, at: usize) -> bool {
    FLAGS.iter().any(|flag| {
        flag.char_indices().skip(1).any(|(i, _)| {
            at.checked_sub(i).and_then(|start| text.get(start..)).is_some_and(|from| from.starts_with(flag))
        })
    })
}

/// Whether `c` is a letter written from right to left.
pub fn is_right_to_left(c: char) -> bool {
    within(c, RIGHT_TO_LEFT)
}

/// Whether `text` is written from right to left: one letter in twenty or more
/// is. The keys, tags and source strings of a catalogue are Latin: those
/// tried held from one in ten to seven in ten, and code with some Arabic in
/// it at most one in fifty.
pub fn right_to_left(text: &str) -> bool {
    let (mut all, mut rtl) = (0u64, 0u64);
    for c in text.chars().filter(|c| c.is_alphabetic()) {
        all += 1;
        rtl += u64::from(is_right_to_left(c));
    }
    rtl > 0 && rtl.saturating_mul(20) >= all
}
