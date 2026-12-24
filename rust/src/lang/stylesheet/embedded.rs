//! CSS in a string of code (#151): a style library's template
//! (`` styled.div`padding: 8px` ``), or the `<style>` elements of a string
//! that holds HTML. The pack says which strings are which and where each
//! `${…}` is; here they are read as any stylesheet is, on the file's lines.
use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

use super::css::{self, Dialect};
use super::{BUILT, Declaration, Sheet, blocks, style_blocks};
use crate::lang::markup::Markup;

/// Where a custom property defined in a string can be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Reach {
    /// By every style of the package, as one in a `.css` file is.
    Package,
    /// By the component the file is.
    File,
    /// In the page the string is, which has none of the package's either.
    Page,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Embedded {
    pub declarations: Vec<Declaration>,
    pub reach: Reach,
}

/// What an e-mail's HTML says and a page's never does: rules for Outlook and
/// for how a mail service rewrites it.
static MAIL: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\[if [^\]]*\bmso\b|\bmso-[a-z]|\.ExternalClass\b|[#-]outlook\b|x-apple-disable-message-reformatting",
    )
    .ok()
});

/// A template string's contents, each `${…}` in it as `BUILT`.
pub struct Written {
    text: String,
    row: usize,
}

impl Written {
    /// `range` of `text`, which begins on `row`; `holes` are in order, in `text`.
    pub fn new(text: &str, range: Range<usize>, row: usize, holes: &[Range<usize>]) -> Written {
        let mut out = String::with_capacity(range.len());
        let mut at = range.start;
        for hole in holes {
            out.push_str(text.get(at..hole.start).unwrap_or_default());
            // A line that ends inside one still ends, so every row is the file's.
            let hidden = text.get(hole.clone()).unwrap_or_default().bytes();
            out.extend(hidden.map(|b| if b == b'\n' { '\n' } else { BUILT }));
            at = hole.end;
        }
        out.push_str(text.get(at..range.end).unwrap_or_default());
        Written { text: out, row }
    }

    /// A style library's template: a rule's body, or rules.
    pub fn library(&self, reach: Reach) -> Embedded {
        self.css(Dialect::Library, reach)
    }

    /// The text of a `<style>` element.
    pub fn element(&self) -> Embedded {
        self.css(Dialect::Browser, Reach::File)
    }

    fn css(&self, dialect: Dialect, reach: Reach) -> Embedded {
        let mut sheet = Sheet::default();
        css::read(&self.text, 0..self.text.len(), self.row, dialect, &mut sheet);
        Embedded { declarations: sheet.declarations, reach }
    }

    /// The `<style>` elements in a string of HTML. One never closed is a
    /// mention of the tag, not an element. An e-mail's are left out: a mail
    /// client drops `var()`, so there is no token its values could come from.
    pub fn page(&self) -> Option<Embedded> {
        let mut found = style_blocks(&self.text, Markup::Page);
        found.retain(|b| self.text.get(b.end..).is_some_and(|rest| rest.starts_with("</")));
        if found.is_empty() || MAIL.as_ref().is_some_and(|m| m.is_match(&self.text)) {
            return None;
        }
        let mut sheet = Sheet::default();
        blocks(&self.text, self.row, found, &mut sheet);
        Some(Embedded { declarations: sheet.declarations, reach: Reach::Page })
    }
}
