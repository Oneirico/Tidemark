//! Prose as sentences: it is wrapped at some width, so a line break inside a
//! paragraph is a space to whoever reads it (#160, #162). What ends a
//! paragraph still ends a line: an empty line, a list item, a heading, a table
//! row, a fence. Two readings, for two kinds of text: `unwrapped` for what is
//! written in code, a description or a comment, where a section (`Args:`), each
//! parameter in one and a capitalised line stand apart; `flowed` for a block
//! the Markdown reader has already cut out.
use std::sync::LazyLock;

use regex::Regex;

/// The sections of a docstring, in Google's, NumPy's and Markdown's spelling.
const SECTIONS: &str = r"(?:keyword\s+)?(?:arg(?:ument)?s?|param(?:eter)?s?|inputs?|outputs?|returns?|responses?|yields?|raises|throws|errors?|examples?|usage|notes?|warnings?|options|fields|attributes|references|see\s+also)";

/// `- a`, `* a`, `1. a`, `(2) a`, `b) a`. A line that opens with a longer
/// dash goes on with the sentence before it.
const ITEM: &str = r"(?:[-*+•‣◦]|\d{1,3}[.)]|\(\w{1,3}\)|[A-Za-z]\))(?:\s|$)";

static OPENS: LazyLock<Option<Regex>> = LazyLock::new(|| {
    // An item, a heading, a table row, a quote, a tagged line (`:param x:`,
    // `@returns`), a label in capitals (`USE WHEN:`).
    Regex::new(&format!(r"^(?:{ITEM}|#{{1,6}}\s|\||>|:\w+[^:]*:|@\w|[A-Z][A-Z _-]+:)")).ok()
});
static SECTION: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(&format!(r"(?i)^(?:#+\s*)?[*_]*{SECTIONS}[*_]*\s*:")).ok());
/// `path: …`, `path (str, optional): …`, `path - …`, inside a section.
static ENTRY: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^[`*_]*[\w.\[\]-]+[`*_]*\s*(?:\([^)]*\)\s*)?(?::|[-–—]\s)").ok());
/// A parameter that stands in for a default (`prompt: override the default
/// one`): said of the parameter, though it reads like an order (`override`).
static STANDS_IN: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"(?i)^[^:\s]+\s*(?:\([^)]*\)\s*)?(?::|[-–—]\s)\s*override\s+(?:the\s+)?default\b").ok()
});
/// A line of a rule, a heading's underline or a table's: no words.
static RULE: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"^[-=~*_|:+\s]{3,}$").ok());

/// A field, alone on its line in a record's header: `Date: …`, `**Status:** …`.
static FIELD: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^[*_]*[A-Z][A-Za-z ]{0,30}[*_]*:(?:[*_\s]|$)").ok());
/// A line break the writer asked for.
const HARD: [&str; 4] = ["  ", "\\", "<br>", "<br/>"];

fn is(re: &LazyLock<Option<Regex>>, line: &str) -> bool {
    re.as_ref().is_some_and(|r| r.is_match(line))
}

/// What the lines so far say of the next one.
#[derive(Default)]
struct Reader {
    fenced: bool,
    /// Past a section's title: a name before a colon is a parameter.
    section: bool,
}

/// How a line stands to the ones around it.
struct Bounds {
    /// It does not go on with the line before.
    opens: bool,
    /// The next does not go on with it.
    closes: bool,
}

impl Reader {
    /// Whether `line` is no part of a paragraph.
    fn alone(&mut self, line: &str) -> bool {
        let fence = line.starts_with("```") || line.starts_with("~~~");
        let alone = [line.is_empty(), fence, self.fenced, is(&RULE, line)].contains(&true);
        self.fenced ^= fence;
        alone
    }

    fn bounds(&mut self, line: &str) -> Bounds {
        let rule = is(&RULE, line);
        let alone = self.alone(line);
        let titled = is(&SECTION, line);
        self.section |= titled || rule;
        let parameter = self.section && is(&ENTRY, line);
        let title = titled && line.trim_end_matches(['*', '_']).ends_with(':');
        Bounds {
            opens: [alone, titled, parameter, is(&OPENS, line), opens_sentence(line)].contains(&true),
            closes: [alone, title, line.starts_with(['#', '|'])].contains(&true),
        }
    }
}

/// `text` with each paragraph on one line. `starred`: a block comment, each of
/// whose lines may open with a `*` that is no list item.
pub fn unwrapped(text: &str, starred: bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut reader = Reader::default();
    // Where in `out` the paragraph and its last line start, while it is open.
    let mut open: Option<(usize, usize)> = None;
    for raw in breaks(text).split('\n') {
        let line = raw.trim();
        let line = line.strip_prefix('*').filter(|_| starred).map_or(line, str::trim_start);
        let bounds = reader.bounds(line);
        let goes_on = open.filter(|(paragraph, last)| {
            let since = |at: usize| out.get(at..).unwrap_or_default();
            !(bounds.opens || columns(since(*last), line) || reader.section && stands_in(since(*paragraph), line))
        });
        if !out.is_empty() {
            out.push(if goes_on.is_some() { ' ' } else { '\n' });
        }
        let start = out.len();
        out.push_str(line);
        open = (!bounds.closes).then_some((goes_on.map_or(start, |(paragraph, _)| paragraph), start));
    }
    out
}

/// Two rows of a table written without its outer `|`.
fn columns(last: &str, line: &str) -> bool {
    last.contains('|') && line.contains('|')
}

/// `text`, Markdown prose, with each line break inside a paragraph as a space:
/// byte for byte as long, so an offset in one is an offset in the other.
pub fn flowed(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut reader = Reader::default();
    let mut last: Option<&str> = None;
    for raw in text.split('\n') {
        let line = raw.trim();
        let alone = reader.alone(line);
        if let Some(last) = last {
            let ended = last.is_empty() || last.starts_with(['#', '|']) || HARD.iter().any(|h| last.ends_with(h));
            let opens = [alone, is(&OPENS, line), is(&FIELD, line), columns(last, line)].contains(&true);
            out.push(if ended || opens { '\n' } else { ' ' });
        }
        out.push_str(raw);
        last = Some(if alone { "" } else { raw });
    }
    out
}

/// The line `at` is on in `text`, whose first line is `first`.
pub fn line_at(text: &str, at: usize, first: u32) -> u32 {
    let breaks = text.get(..at).unwrap_or_default().matches('\n').count();
    first.saturating_add(u32::try_from(breaks).unwrap_or(u32::MAX))
}

/// Whether the paragraph so far opens by naming a default with `line` added.
/// The opening is short, so a long paragraph is past it.
fn stands_in(paragraph: &str, line: &str) -> bool {
    paragraph.len() < 200 && is(&STANDS_IN, &format!("{paragraph} {line}"))
}

/// Every line break as `\n`: a carriage return's, and one written as an escape
/// in a string whose pack hands it on as written. A `\` at a line's end takes
/// the break out of the string.
fn breaks(text: &str) -> String {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    text.replace("\\\n", "").replace("\\r\\n", "\n").replace("\\n", "\n").replace("\\t", " ")
}

/// A capitalised word: a line of its own, in descriptions written without
/// full stops ("Never shows raw errors", then "The user sees a summary").
fn opens_sentence(line: &str) -> bool {
    let mut chars = line.chars();
    chars.next().is_some_and(char::is_uppercase) && chars.next().is_some_and(char::is_lowercase)
}

#[cfg(test)]
mod tests;
