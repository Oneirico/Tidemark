//! Markup whose `{…}` holds code (Astro, Svelte), read for its blocks: what
//! a string, template or comment of that code holds is no tag.
use super::{Block, FENCE, Special, page, special};

/// Elements that are never closed.
const VOID: &[&str] =
    &["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source", "track", "wbr"];

/// What the reader is inside; inside none, the file's own markup.
enum Inside {
    /// `{…}`.
    Code,
    /// `` `…` `` in code.
    Template,
    /// A tag, and whether it opens an element that is to be closed.
    Tag(bool),
    /// A quoted value of a tag.
    Quoted(u8),
    /// An element in code (`{on && <p>…</p>}`), and how many are open.
    Element(usize),
}

pub(super) struct Reader<'t> {
    text: &'t str,
    /// None at the end, or past what never closes.
    at: Option<usize>,
    inside: Vec<Inside>,
    /// Where the file's own markup was last left.
    left: usize,
    /// Whether code may hold elements, as Astro's does.
    elements: bool,
    out: Vec<Block>,
}

impl<'t> Reader<'t> {
    pub(super) fn new(text: &'t str, at: usize, elements: bool) -> Reader<'t> {
        Reader { text, at: Some(at), inside: Vec::new(), left: at, elements, out: Vec::new() }
    }

    pub(super) fn blocks(mut self) -> Vec<Block> {
        while let Some((at, byte)) = self.peek() {
            if self.inside.is_empty() {
                self.left = at;
            }
            self.at = match self.inside.last() {
                Some(Inside::Code) => self.code(at, byte),
                Some(Inside::Template) => self.template(at, byte),
                Some(Inside::Tag(opens)) => self.tag(at, byte, *opens),
                Some(Inside::Quoted(quote)) => self.quoted(at, byte, *quote),
                Some(Inside::Element(_)) | None => self.markup(at, byte),
            };
        }
        // Something never closed, or was misread as open (a quote in a regex):
        // from there on, the tags alone.
        if !self.inside.is_empty() {
            self.out.retain(|b| b.open < self.left);
            self.out.extend(page(self.text, self.left));
        }
        self.out
    }

    /// Where the first line that starts with `---` is, outside a template or
    /// comment, when the text from here is code.
    pub(super) fn fence(mut self) -> Option<usize> {
        self.inside.push(Inside::Code);
        while let Some((at, byte)) = self.peek() {
            if byte == b'-' && matches!(self.inside.last(), Some(Inside::Code)) && self.starts_a_line(at) {
                return Some(at);
            }
            self.at = match self.inside.last() {
                Some(Inside::Template) => self.template(at, byte),
                _ => self.code(at, byte),
            };
            // A `}` too many is the script's mistake, not its end.
            if self.inside.is_empty() {
                self.inside.push(Inside::Code);
            }
        }
        None
    }

    fn peek(&self) -> Option<(usize, u8)> {
        let at = self.at?;
        self.text.as_bytes().get(at).map(|b| (at, *b))
    }

    fn rest(&self, at: usize) -> &'t [u8] {
        self.text.as_bytes().get(at..).unwrap_or_default()
    }

    fn starts_a_line(&self, at: usize) -> bool {
        let before = self.text.as_bytes().get(..at).unwrap_or_default();
        let blank = before.iter().rev().find(|b| !matches!(b, b' ' | b'\t'));
        self.rest(at).starts_with(FENCE.as_bytes()) && blank == Some(&b'\n')
    }

    fn code(&mut self, at: usize, byte: u8) -> Option<usize> {
        match byte {
            // In a regex, what is escaped opens nothing.
            b'\\' => return Some(at + 2),
            b'"' | b'\'' => return Some(self.string(at, byte)),
            b'`' => self.inside.push(Inside::Template),
            b'{' => self.inside.push(Inside::Code),
            b'}' => {
                self.inside.pop();
            }
            b'/' if self.rest(at).starts_with(b"//") => return self.past(at, b"\n"),
            b'/' if self.rest(at).starts_with(b"/*") => return self.past(at + 2, b"*/"),
            b'<' if self.elements => return self.element(at),
            _ => {}
        }
        Some(at + 1)
    }

    /// Past the string that opens at `at`. One that does not close on its
    /// line is an apostrophe.
    fn string(&self, at: usize, quote: u8) -> usize {
        let mut escaped = false;
        for (i, b) in self.rest(at + 1).iter().enumerate() {
            match b {
                _ if escaped => escaped = false,
                b'\\' => escaped = true,
                b'\n' => break,
                b if *b == quote => return at + 1 + i + 1,
                _ => {}
            }
        }
        at + 1
    }

    fn past(&self, at: usize, end: &[u8]) -> Option<usize> {
        self.rest(at).windows(end.len()).position(|w| w == end).map(|i| at + i + end.len())
    }

    fn template(&mut self, at: usize, byte: u8) -> Option<usize> {
        match byte {
            b'\\' => return Some(at + 2),
            b'`' => {
                self.inside.pop();
            }
            b'$' if self.rest(at).starts_with(b"${") => {
                self.inside.push(Inside::Code);
                return Some(at + 2);
            }
            _ => {}
        }
        Some(at + 1)
    }

    fn markup(&mut self, at: usize, byte: u8) -> Option<usize> {
        match byte {
            b'<' => return self.element(at),
            b'{' => self.inside.push(Inside::Code),
            // An element left open ends with the code around it.
            b'}' if !self.inside.is_empty() => {
                self.inside.pop();
                self.inside.pop();
            }
            _ => {}
        }
        Some(at + 1)
    }

    /// Reads the `<` at `at`, in markup or in code.
    fn element(&mut self, at: usize) -> Option<usize> {
        match special(self.text, at) {
            Special::None => {}
            Special::Skip(next) => return next,
            Special::Block(block, next) => {
                self.out.push(block);
                // Its own closing tag closes no element.
                return next.map(|n| if self.rest(n).starts_with(b"</") { n + 2 } else { n });
            }
        }
        let after = self.rest(at + 1);
        let named = |b: Option<&u8>| b.is_some_and(|b| b.is_ascii_alphabetic() || *b == b'>');
        if after.first() == Some(&b'/') && named(after.get(1)) {
            self.close();
            return Some(at + 2);
        }
        // `a < b` is no tag.
        if !named(after.first()) {
            return Some(at + 1);
        }
        let length = after.iter().position(|b| b.is_ascii_whitespace() || matches!(b, b'/' | b'>'));
        let end = at + 1 + length.unwrap_or(after.len());
        let name = self.text.get(at + 1..end).unwrap_or_default();
        self.inside.push(Inside::Tag(!VOID.contains(&name)));
        Some(end)
    }

    fn tag(&mut self, at: usize, byte: u8, opens: bool) -> Option<usize> {
        match byte {
            b'"' | b'\'' => self.inside.push(Inside::Quoted(byte)),
            b'`' => self.inside.push(Inside::Template),
            b'{' => self.inside.push(Inside::Code),
            b'>' => {
                self.inside.pop();
                let closed = at.checked_sub(1).is_some_and(|b| self.rest(b).first() == Some(&b'/'));
                if opens && !closed {
                    self.open();
                }
            }
            _ => {}
        }
        Some(at + 1)
    }

    fn quoted(&mut self, at: usize, byte: u8, quote: u8) -> Option<usize> {
        if byte == quote {
            self.inside.pop();
        } else if byte == b'{' && !self.elements {
            // Svelte's `class="a {on ? "b" : ""}"`; to Astro it is text.
            self.inside.push(Inside::Code);
        }
        Some(at + 1)
    }

    /// The file's own markup needs no count: nothing around it is code.
    fn open(&mut self) {
        match self.inside.last_mut() {
            Some(Inside::Element(open)) => *open += 1,
            Some(_) => self.inside.push(Inside::Element(1)),
            None => {}
        }
    }

    fn close(&mut self) {
        if let Some(Inside::Element(open)) = self.inside.last_mut() {
            *open -= 1;
            if *open == 0 {
                self.inside.pop();
            }
        }
    }
}
