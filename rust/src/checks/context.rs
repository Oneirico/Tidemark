//! What a check is given: the files of one run, each read once and parsed on
//! first use. Built by the engine; a check is a pure function of it.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use crate::checks::documents::{Documents, NO_DOCUMENTS};
use crate::checks::finding::Scope;
use crate::checks::glob::matches_any;
use crate::checks::parallel;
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
    parsed: OnceLock<Parsed>,
    code: OnceLock<Vec<String>>,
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
        SourceFile { abs, rel, pack, is_test, scope, text, raw, parsed: OnceLock::new(), code: OnceLock::new() }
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

/// A file larger than this is generated or bundled, not maintained by hand:
/// neither the engine nor a check reads it.
pub const MAX_BYTES: u64 = 1024 * 1024;

pub struct Ctx<'a> {
    pub root: &'a Path,
    pub files: &'a [SourceFile],
    /// Repository-relative paths of the files no pack reads (`.yml`,
    /// `AGENTS.md`), under the same exclusions as `files`, sorted: some checks
    /// read them as text.
    pub others: &'a [String],
    /// The config's `ownDomains`: hosts that are the repository's own.
    pub own_domains: &'a [String],
    /// Threads a check may spread its work over with `each` (#77); 1 runs it here.
    pub workers: usize,
    /// The config's `documents` (#86): which of `others` are decision
    /// records, specs and changes.
    pub documents: &'a Documents,
    /// When the CLI read them from git: how old the files are (#90).
    pub ages: Option<&'a Ages>,
}

/// When each file was last committed, and the moment that is judged from,
/// both in seconds since the epoch. Read from git by the CLI, as hotspots
/// are, so a check stays a function of what it is given; `now` is the
/// commit's own time, not the clock's, so a commit is judged the same on
/// every run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ages {
    pub now: i64,
    /// Repository-relative path → its last commit's time. A file git has no
    /// commit for is not here: it is new, so not old.
    pub last: BTreeMap<String, i64>,
}

impl<'a> Ctx<'a> {
    /// A run over `files` alone, with no other files and no own domains.
    pub fn new(root: &'a Path, files: &'a [SourceFile]) -> Ctx<'a> {
        Ctx { root, files, others: &[], own_domains: &[], workers: 1, documents: &NO_DOCUMENTS, ages: None }
    }

    /// `f` of each of `files`, in order, spread over `workers` threads: for
    /// the part of a check that reads one file at a time.
    pub fn each<R: Send>(&self, files: &[&SourceFile], f: impl Fn(&SourceFile) -> R + Sync) -> Vec<R> {
        parallel::map(files, 16, self.workers, |file| f(file))
    }

    /// `(rel, text)` of each of `others` that matches `globs`. One that cannot
    /// be read, is too large or is not UTF-8 is left out: a check reading
    /// these looks for what they say, and has nothing to say about the rest.
    pub fn read_others(&self, globs: &[String]) -> Vec<(String, String)> {
        let readable = |rel: &String| self.read_other(rel).map(|text| (rel.clone(), text));
        self.others.iter().filter(|rel| matches_any(rel, globs)).filter_map(readable).collect()
    }

    /// The text of one of `others`, under the same terms as `read_others`.
    pub fn read_other(&self, rel: &str) -> Option<String> {
        let path = self.root.join(rel);
        let small = std::fs::metadata(&path).is_ok_and(|m| m.len() <= MAX_BYTES);
        small.then(|| std::fs::read_to_string(&path).ok()).flatten()
    }
}
