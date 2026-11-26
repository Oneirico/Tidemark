//! What a check is given: the files of one run, each read once and parsed on
//! first use. Built by the engine; a check is a pure function of it.
use std::cell::OnceCell;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::checks::finding::Scope;
use crate::lang::{self, Pack, Parsed};

/// How long one file may take to parse before it is reported, not trusted.
pub const PARSE_BUDGET: Duration = Duration::from_millis(2_000);

pub struct SourceFile {
    pub abs: PathBuf,
    /// Repository-relative, forward slashes.
    pub rel: String,
    pub pack: &'static Pack,
    pub is_test: bool,
    pub scope: Scope,
    pub text: String,
    /// `text` split on `\n`.
    pub raw: Vec<String>,
    parsed: OnceCell<Parsed>,
    code: OnceCell<Vec<String>>,
}

impl SourceFile {
    pub fn new(
        abs: PathBuf,
        rel: String,
        pack: &'static Pack,
        is_test: bool,
        scope: Scope,
        text: String,
    ) -> SourceFile {
        let raw = text.split('\n').map(str::to_owned).collect();
        SourceFile { abs, rel, pack, is_test, scope, text, raw, parsed: OnceCell::new(), code: OnceCell::new() }
    }

    /// The syntax tree, parsed on first use.
    pub fn parsed(&self) -> &Parsed {
        self.parsed.get_or_init(|| lang::parse(self.pack, &self.rel, &self.text, PARSE_BUDGET))
    }

    /// `raw` with every comment blanked to spaces: what is code on each line.
    pub fn code(&self) -> &[String] {
        self.code.get_or_init(|| lang::blank_comments(&self.raw, &self.parsed().comments))
    }
}

pub struct Ctx<'a> {
    pub root: &'a Path,
    pub files: &'a [SourceFile],
}
