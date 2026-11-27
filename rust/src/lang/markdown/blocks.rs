//! Blocks, one line at a time: which lines are a heading, a paragraph, an
//! item, a quote, code or a comment. Then the prose of each is read inline,
//! once every reference definition is known.
use super::inline::{self, Defs};
use super::{Block, Kind, Lines};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Open {
    Paragraph,
    Item(Option<bool>),
    Quote,
    /// The fence's character and length, and its indentation in columns.
    Fence(u8, usize, usize),
    Indented,
    Comment,
}

struct Pending {
    open: Open,
    start: u32,
    end: u32,
    lines: Vec<String>,
    info: String,
}

struct Reader {
    blocks: Vec<(Kind, Lines, String)>,
    pending: Option<Pending>,
    /// Inside a list: an indented line continues it rather than starting code.
    in_list: bool,
}

/// Columns of leading whitespace (a tab to the next multiple of 4), and the rest.
fn indentation(line: &str) -> (usize, &str) {
    let mut cols = 0usize;
    for (i, ch) in line.char_indices() {
        match ch {
            ' ' => cols += 1,
            '\t' => cols += 4 - cols % 4,
            _ => return (cols, line.get(i..).unwrap_or_default()),
        }
    }
    (cols, "")
}

/// `line` without up to `cols` columns of leading spaces.
fn dedent(line: &str, cols: usize) -> &str {
    let mut taken = 0usize;
    for (i, ch) in line.char_indices() {
        let width = match ch {
            ' ' => 1,
            '\t' => 4 - taken % 4,
            _ => return line.get(i..).unwrap_or_default(),
        };
        if taken + width > cols {
            return line.get(i..).unwrap_or_default();
        }
        taken += width;
    }
    ""
}

fn fence_open(rest: &str) -> Option<(u8, usize, String)> {
    let ch = *rest.as_bytes().first().filter(|b| matches!(b, b'`' | b'~'))?;
    let len = rest.bytes().take_while(|&b| b == ch).count();
    let info = rest.get(len..).unwrap_or_default().trim();
    // A backtick in a backtick fence's info is a code span, not a fence.
    (len >= 3 && !(ch == b'`' && info.contains('`'))).then(|| (ch, len, info.to_owned()))
}

fn fence_closes(rest: &str, ch: u8, len: usize) -> bool {
    let run = rest.bytes().take_while(|&b| b == ch).count();
    run >= len && rest.get(run..).is_some_and(|r| r.trim().is_empty())
}

fn atx(rest: &str) -> Option<(u8, String)> {
    let hashes = rest.bytes().take_while(|&b| b == b'#').count();
    let after = rest.get(hashes..).unwrap_or_default();
    if !(1..=6).contains(&hashes) || !(after.is_empty() || after.starts_with([' ', '\t'])) {
        return None;
    }
    let text = after.trim();
    // A closing run of `#` is decoration when a space separates it from the text.
    let stripped = text.trim_end_matches('#');
    let text = if stripped.is_empty() || stripped.ends_with([' ', '\t']) { stripped.trim_end() } else { text };
    Some((u8::try_from(hashes).unwrap_or(6), text.to_owned()))
}

fn setext(rest: &str) -> Option<u8> {
    let line = rest.trim_end();
    let level = match line.as_bytes().first() {
        Some(b'=') => 1,
        Some(b'-') => 2,
        _ => return None,
    };
    let ch = if level == 1 { '=' } else { '-' };
    line.chars().all(|c| c == ch).then_some(level)
}

fn thematic(rest: &str) -> bool {
    let marks: Vec<char> = rest.chars().filter(|c| !c.is_whitespace()).collect();
    marks.len() >= 3
        && matches!(marks.first(), Some('-' | '*' | '_'))
        && marks.windows(2).all(|w| w.first() == w.last())
}

/// A list item: whether it is ordered and starts at 1, its task box, its text.
fn item(rest: &str) -> Option<(Option<bool>, Option<bool>, &str)> {
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    let (ordered, after) = if digits == 0 {
        let after = rest.strip_prefix(['-', '*', '+'])?;
        (None, after)
    } else {
        let after = rest.get(digits..).unwrap_or_default().strip_prefix(['.', ')']).filter(|_| digits <= 9)?;
        (Some(rest.get(..digits) == Some("1")), after)
    };
    if !(after.is_empty() || after.starts_with([' ', '\t'])) {
        return None;
    }
    let text = after.trim_start();
    for (mark, done) in [("[ ] ", false), ("[x] ", true), ("[X] ", true)] {
        if let Some(t) = text.strip_prefix(mark).or_else(|| (text == mark.trim_end()).then_some("")) {
            return Some((ordered, Some(done), t));
        }
    }
    Some((ordered, None, text))
}

impl Reader {
    fn close(&mut self) {
        let Some(p) = self.pending.take() else { return };
        let lines = Lines { start: p.start, end: p.end };
        let kind = match p.open {
            Open::Paragraph => Kind::Paragraph,
            Open::Item(task) => Kind::Item { task },
            Open::Quote => Kind::Quote,
            // Reaching close() rather than its closing fence: the fence ran to the end.
            Open::Fence(..) => Kind::Code { info: Some(p.info), closed: false },
            Open::Indented => Kind::Code { info: None, closed: true },
            Open::Comment => Kind::Html,
        };
        let mut body = p.lines;
        if matches!(p.open, Open::Fence(..)) {
            // The opening fence's own line holds no body.
            body.drain(..body.len().min(1));
        }
        if p.open == Open::Indented {
            while body.last().is_some_and(|l| l.trim().is_empty()) {
                body.pop();
            }
        }
        self.blocks.push((kind, lines, body.join("\n")));
    }

    fn start(&mut self, open: Open, n: u32, first: &str) {
        self.close();
        self.pending = Some(Pending { open, start: n, end: n, lines: vec![first.to_owned()], info: String::new() });
    }

    fn push(&mut self, n: u32, line: &str) {
        if let Some(p) = self.pending.as_mut() {
            p.lines.push(line.to_owned());
            p.end = n;
        }
    }

    fn open(&self) -> Option<Open> {
        self.pending.as_ref().map(|p| p.open)
    }

    /// A line inside code or a comment, which no other construct interrupts.
    /// Whether the line was taken.
    fn verbatim(&mut self, n: u32, line: &str) -> bool {
        let (indent, rest) = indentation(line);
        match self.open() {
            Some(Open::Fence(ch, len, cols)) => {
                if indent <= cols + 3 && fence_closes(rest, ch, len) {
                    let p = self.pending.take();
                    if let Some(p) = p {
                        let kind = Kind::Code { info: Some(p.info), closed: true };
                        let body = p.lines.get(1..).unwrap_or_default().join("\n");
                        self.blocks.push((kind, Lines { start: p.start, end: n }, body));
                    }
                } else {
                    self.push(n, dedent(line, cols));
                }
                true
            }
            Some(Open::Comment) => {
                self.push(n, line);
                if line.contains("-->") {
                    self.close();
                }
                true
            }
            Some(Open::Indented) if rest.is_empty() || indent >= 4 => {
                self.push(n, dedent(line, 4));
                true
            }
            _ => false,
        }
    }

    fn line(&mut self, n: u32, line: &str) {
        if self.verbatim(n, line) {
            return;
        }
        let (indent, rest) = indentation(line);
        if rest.is_empty() {
            self.close();
            return;
        }
        let block_start = indent <= 3 || self.in_list;
        if self.code(n, line, block_start) || self.underline(n, indent, rest) {
            return;
        }
        if block_start && self.structure(n, indent, rest) {
            return;
        }
        match self.open() {
            Some(Open::Paragraph | Open::Item(_) | Open::Quote) => self.push(n, rest),
            _ => {
                if indent == 0 {
                    self.in_list = false;
                }
                self.start(Open::Paragraph, n, rest);
            }
        }
    }

    /// A line that opens a fence, or starts indented code. Whether it did.
    fn code(&mut self, n: u32, line: &str, block_start: bool) -> bool {
        let (indent, rest) = indentation(line);
        if let Some((ch, len, info)) = fence_open(rest).filter(|_| block_start) {
            self.start(Open::Fence(ch, len, indent), n, "");
            if let Some(p) = self.pending.as_mut() {
                p.info = info;
            }
            return true;
        }
        if indent >= 4 && !self.in_list && self.open().is_none() {
            self.start(Open::Indented, n, dedent(line, 4));
            return true;
        }
        false
    }

    /// A setext underline, which makes the open paragraph a heading. Whether it was one.
    fn underline(&mut self, n: u32, indent: usize, rest: &str) -> bool {
        let level = setext(rest).filter(|_| indent <= 3 && self.open() == Some(Open::Paragraph));
        let (Some(level), Some(p)) = (level, self.pending.as_ref()) else { return false };
        let lines = Lines { start: p.start, end: n };
        let text = p.lines.join(" ");
        self.pending = None;
        self.blocks.push((Kind::Heading { level }, lines, text));
        true
    }

    /// A line that starts a heading, break, comment, quote or item. Whether it did.
    fn structure(&mut self, n: u32, indent: usize, rest: &str) -> bool {
        if let Some((level, text)) = atx(rest) {
            self.close();
            self.in_list &= indent > 0;
            self.blocks.push((Kind::Heading { level }, Lines { start: n, end: n }, text));
        } else if thematic(rest) {
            self.close();
            self.in_list = false;
            self.blocks.push((Kind::Break, Lines { start: n, end: n }, String::new()));
        } else if rest.starts_with("<!--") {
            self.start(Open::Comment, n, rest);
            if rest.get(4..).is_some_and(|r| r.contains("-->")) {
                self.close();
            }
        } else if let Some(quoted) = rest.strip_prefix('>') {
            let quoted = quoted.strip_prefix(' ').unwrap_or(quoted);
            if self.open() == Some(Open::Quote) {
                self.push(n, quoted);
            } else {
                self.start(Open::Quote, n, quoted);
            }
        } else if let Some((ordered, task, text)) = item(rest) {
            // Inside a paragraph, only `1.` or a bullet with text starts a list:
            // `1986. was a year` wrapped onto a new line stays prose.
            let in_paragraph = self.open() == Some(Open::Paragraph);
            if in_paragraph && (ordered == Some(false) || text.is_empty()) {
                return false;
            }
            self.start(Open::Item(task), n, text);
            self.in_list = true;
        } else {
            return false;
        }
        true
    }
}

/// The blocks of `lines`, the first of which is line `offset + 1` of the file.
pub(super) fn read(lines: &[&str], offset: usize) -> Vec<Block> {
    let mut reader = Reader { blocks: Vec::new(), pending: None, in_list: false };
    for (i, line) in lines.iter().enumerate() {
        reader.line(u32::try_from(offset + i + 1).unwrap_or(u32::MAX), line);
    }
    reader.close();
    let mut defs = Defs::new();
    let mut raw = reader.blocks;
    for (kind, _, text) in &mut raw {
        if *kind != Kind::Paragraph {
            continue;
        }
        let found: Vec<_> = text.split('\n').map(inline::definition).collect();
        if found.iter().all(Option::is_some) {
            *kind = Kind::Definitions;
        }
        // The first definition of a label wins, as in CommonMark.
        for (label, target) in found.into_iter().flatten() {
            defs.entry(label).or_insert(target);
        }
    }
    raw.into_iter().map(|(kind, lines, text)| finish(kind, lines, text, &defs)).collect()
}

fn finish(kind: Kind, lines: Lines, text: String, defs: &Defs) -> Block {
    let prose = matches!(kind, Kind::Heading { .. } | Kind::Paragraph | Kind::Item { .. } | Kind::Quote);
    if kind == Kind::Definitions {
        let links = text
            .split('\n')
            .zip(lines.start..)
            .filter_map(|(l, line)| inline::definition(l).map(|(label, target)| (label, target, line)))
            .map(|(text, target, line)| super::Link { text, target, line, image: false })
            .collect();
        return Block { kind, lines, text, plain: String::new(), links, code: Vec::new() };
    }
    if !prose {
        return Block { kind, lines, text, plain: String::new(), links: Vec::new(), code: Vec::new() };
    }
    let found = inline::scan(&text, lines.start, defs);
    Block { kind, lines, text, plain: found.plain, links: found.links, code: found.code }
}
