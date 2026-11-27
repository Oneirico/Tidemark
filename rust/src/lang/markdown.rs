//! A Markdown reader for the document checks (#86, ADR-0003 §7): front matter,
//! headings, paragraphs, list items, quotes, fenced and indented code, HTML
//! comments, and the links and code spans inside the prose. Hand-written
//! rather than a grammar, because the checks ask a document for its lines'
//! structure, not for a tree of emphasis, and Markdown has no syntax errors for
//! a grammar's recovery to report.
//!
//! Not a pack: a document is not code, so no code check reads it. Like the
//! packs it imports nothing of Tidemark's. Linear in the text: brackets and
//! backticks are paired in one pass, and nothing else looks further ahead
//! than `inline::REACH` bytes.
//!
//! Where it departs from CommonMark, it departs toward reading prose as prose:
//! a quote's contents stay a quote, an HTML block other than a comment is a
//! paragraph, and a list item's nesting is not kept (every item is one block).
mod blocks;
mod front;
mod inline;
mod pairs;

pub use inline::plain;

/// 1-based, inclusive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lines {
    pub start: u32,
    pub end: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// ATX (`## x`) or setext (underlined) heading, level 1–6.
    Heading {
        level: u8,
    },
    Paragraph,
    /// One list item, with its continuation lines; `task` is `[ ]` (false) or `[x]` (true).
    Item {
        task: Option<bool>,
    },
    /// A block quote, `>` removed; its contents are not read as blocks.
    Quote,
    /// Fenced (`info` is the text after the fence, maybe empty) or indented
    /// (`info` is None). `closed` is false when the fence runs to the end.
    Code {
        info: Option<String>,
        closed: bool,
    },
    /// An HTML comment: not prose.
    Html,
    /// Lines that only define reference links: `[label]: target`.
    Definitions,
    /// A thematic break: `---`, `***`, `___`.
    Break,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    /// The link text, as plain text (an image's alt text).
    pub text: String,
    /// As written: a URL, a path, an `#anchor`, or a path with one.
    pub target: String,
    pub line: u32,
    pub image: bool,
}

/// An inline code span: `` `rust/src/lang` ``.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Code {
    pub text: String,
    pub line: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub kind: Kind,
    pub lines: Lines,
    /// As written, markers removed: a heading's text, an item's text after its
    /// marker, a quote without `>`, a code block's body.
    pub text: String,
    /// The prose with its markup removed (links as their text, code spans as
    /// their contents); empty for code, HTML and breaks.
    pub plain: String,
    pub links: Vec<Link>,
    pub code: Vec<Code>,
}

/// A `key: value` from front matter, or a `**Key:** value` line in the prose.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    pub key: String,
    /// Quotes removed; a front-matter value's continuation lines joined by `\n`.
    pub value: String,
    pub line: u32,
}

/// YAML front matter between `---` lines at the very top. Read as top-level
/// `key: value` pairs only: enough for a status or a date, not YAML.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrontMatter {
    pub lines: Lines,
    pub fields: Vec<Field>,
}

/// A heading and what follows it up to the next heading of its level or higher:
/// `blocks[heading + 1..end]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Section {
    pub heading: usize,
    pub end: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Document {
    pub front_matter: Option<FrontMatter>,
    pub blocks: Vec<Block>,
}

/// Read `text` as Markdown. Every text is a document: there is nothing to fail.
pub fn read(text: &str) -> Document {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    // `lines` takes `\r\n` and a final newline as a reader does.
    let lines: Vec<&str> = text.lines().collect();
    let (front_matter, skip) = match front::split(&lines) {
        Some((front, used)) => (Some(front), used),
        None => (None, 0),
    };
    let blocks = blocks::read(lines.get(skip..).unwrap_or_default(), skip);
    Document { front_matter, blocks }
}

impl Document {
    /// Front matter's fields, then every `**Key:** value` line of a paragraph
    /// or item, in document order.
    pub fn fields(&self) -> Vec<Field> {
        let mut out: Vec<Field> = self.front_matter.iter().flat_map(|f| f.fields.iter().cloned()).collect();
        for block in &self.blocks {
            if matches!(block.kind, Kind::Paragraph | Kind::Item { .. }) {
                out.extend(front::labels(block));
            }
        }
        out
    }

    /// The first field named `key`, ignoring case.
    pub fn field(&self, key: &str) -> Option<Field> {
        self.fields().into_iter().find(|f| f.key.eq_ignore_ascii_case(key))
    }

    pub fn headings(&self) -> impl Iterator<Item = &Block> {
        self.blocks.iter().filter(|b| matches!(b.kind, Kind::Heading { .. }))
    }

    /// Every link, in document order.
    pub fn links(&self) -> impl Iterator<Item = &Link> {
        self.blocks.iter().flat_map(|b| b.links.iter())
    }

    /// One section per heading, in order.
    pub fn sections(&self) -> Vec<Section> {
        let level = |b: &Block| match b.kind {
            Kind::Heading { level } => Some(level),
            _ => None,
        };
        let mut out = Vec::new();
        for (i, block) in self.blocks.iter().enumerate() {
            let Some(own) = level(block) else { continue };
            let rest = self.blocks.get(i + 1..).unwrap_or_default();
            let end =
                rest.iter().position(|b| level(b).is_some_and(|l| l <= own)).map_or(self.blocks.len(), |p| i + 1 + p);
            out.push(Section { heading: i, end });
        }
        out
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_documents;
