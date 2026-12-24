//! What a check is given: the files of one run, each read once and parsed on
//! first use. Built by the engine; a check is a pure function of it.
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::checks::Output;
use crate::checks::custom_properties::Properties;
use crate::checks::documents::{Documents, NO_DOCUMENTS};
use crate::checks::finding::{Finding, Scope};
use crate::checks::glob::matches_any;
use crate::checks::machine_written::generated;
use crate::checks::parallel;
pub use crate::checks::reading::{MAX_BYTES, PARSE_BUDGET, read_small};
use crate::lang::markdown::{self, Document};
use crate::lang::stylesheet::{self, Sheet};
use crate::lang::{self, Pack, Parsed, Span, component};

pub struct SourceFile {
    pub abs: PathBuf,
    /// Repository-relative, forward slashes.
    pub rel: String,
    pub pack: &'static Pack,
    pub is_test: bool,
    pub scope: Scope,
    /// Of a component file, its scripts, the rest blanked: what is not code
    /// in the pack's language is not there for a check to misread.
    pub text: String,
    /// `text` split on `\n`.
    pub raw: Vec<String>,
    /// A component file as written.
    whole: Option<String>,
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
        let (text, whole) = match component::scripts(&rel, &text) {
            Some(scripts) => (scripts.text, Some(text)),
            None => (text, None),
        };
        let raw = text.split('\n').map(str::to_owned).collect();
        SourceFile { abs, rel, pack, is_test, scope, text, raw, whole, parsed: OnceLock::new(), code: OnceLock::new() }
    }

    /// The syntax tree, parsed on first use.
    pub fn parsed(&self) -> &Parsed {
        self.parsed.get_or_init(|| lang::parse(self.pack, &self.rel, self.written(), PARSE_BUDGET))
    }

    /// The file as written: with a component's markup, where `text` is its scripts.
    pub fn written(&self) -> &str {
        self.whole.as_deref().unwrap_or(&self.text)
    }

    /// `code`, with a component's markup: where a name may be used that no
    /// script uses.
    pub fn code_and_markup(&self) -> Cow<'_, [String]> {
        match &self.whole {
            Some(whole) => {
                let lines: Vec<String> = whole.split('\n').map(str::to_owned).collect();
                Cow::Owned(lang::blank_comments(&lines, &self.parsed().comments))
            }
            None => Cow::Borrowed(self.code()),
        }
    }

    /// Whether a component's markup uses `name`: `on:click={name}`, `{name(x)}`.
    pub fn markup_uses(&self, name: &str) -> bool {
        let part = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
        self.whole.as_ref().is_some_and(|whole| {
            whole.match_indices(name).any(|(at, _)| {
                let end = at + name.len();
                let (before, after) = (whole.get(..at).unwrap_or_default(), whole.get(end..).unwrap_or_default());
                // A script is in both texts, at one place.
                !before.ends_with(part) && !after.starts_with(part) && self.text.get(at..end) != Some(name)
            })
        })
    }

    /// Whether the file says, at its top, that a program wrote it.
    pub fn generated(&self) -> bool {
        generated(self.written().lines())
    }

    /// `raw` with every comment blanked to spaces: what is code on each line.
    pub fn code(&self) -> &[String] {
        self.code.get_or_init(|| lang::blank_comments(&self.raw, &self.parsed().comments))
    }

    /// The file's code lines: `size` limits them, and hotspots and the JSON
    /// inventory report them (#70) — one count, so the three cannot drift.
    pub fn code_lines(&self) -> u64 {
        count_code(self.code().iter())
    }
}

/// Non-blank lines of code, comments already blanked.
pub fn count_code<'a>(lines: impl Iterator<Item = &'a String>) -> u64 {
    lines.filter(|l| !l.trim().is_empty()).fold(0, |n, _| n.saturating_add(1))
}

/// A Markdown file, read whatever `exclude` says (ADR-0003 §7.2), and
/// parsed on first use.
pub struct DocFile {
    /// Repository-relative, forward slashes.
    pub rel: String,
    pub text: String,
    read: OnceLock<Document>,
}

impl DocFile {
    pub fn new(rel: String, text: String) -> DocFile {
        DocFile { rel, text, read: OnceLock::new() }
    }

    pub fn doc(&self) -> &Document {
        self.read.get_or_init(|| markdown::read(&self.text))
    }
}

/// A stylesheet, or a page or component with `<style>` blocks (#141): in no
/// count of source files, and in `others` unless a pack reads it too (#150).
pub struct StyleFile {
    /// Repository-relative, forward slashes.
    pub rel: String,
    pub is_test: bool,
    pub scope: Scope,
    pub text: String,
    read: OnceLock<Sheet>,
}

impl StyleFile {
    pub fn new(rel: String, is_test: bool, scope: Scope, text: String) -> StyleFile {
        StyleFile { rel, is_test, scope, text, read: OnceLock::new() }
    }

    pub fn sheet(&self) -> &Sheet {
        self.read.get_or_init(|| stylesheet::read(&self.rel, &self.text))
    }

    /// The lines as written, and with its comments blanked, the styles',
    /// those of its `scripts` and a page's own (`<!-- … -->`, alone on its
    /// line): what a waiver is read from.
    pub fn lines(&self, scripts: &[Span]) -> (Vec<String>, Vec<String>) {
        let raw: Vec<String> = self.text.split('\n').map(str::to_owned).collect();
        let mut comments = [&self.sheet().comments, scripts].concat();
        comments.sort_by_key(|c| c.start_byte);
        let mut code = lang::blank_comments(&raw, &comments);
        if stylesheet::is_markup(&self.rel) {
            let comment = |l: &str| l.starts_with("<!--") && l.find("-->").is_some_and(|end| end + 3 == l.len());
            code.iter_mut().filter(|l| comment(l.trim())).for_each(String::clear);
        }
        (raw, code)
    }
}

pub struct Ctx<'a> {
    pub root: &'a Path,
    pub files: &'a [SourceFile],
    /// Repository-relative paths of the files no pack reads (`.yml`,
    /// `AGENTS.md`), under the same exclusions as `files`, sorted: some checks
    /// read them as text.
    pub others: &'a [String],
    /// Every path the walk found, excluded or not, sorted: what is in the
    /// tree, for a check that asks whether a path exists or what a folder
    /// holds. Not narrowed by `--changed`.
    pub tree: &'a [String],
    /// The folders the walk did not enter (`vendor`, `target`, another
    /// repository), sorted: a path under one is there, but not in `tree`.
    pub skipped: &'a [String],
    /// Every Markdown file, sorted by `rel`, whatever `exclude` says
    /// (ADR-0003 §7.2: its defaults hold `docs/**`): the document checks
    /// choose among them by `documents`.
    pub markdown: &'a [DocFile],
    /// The stylesheets, sorted by `rel`, under the same exclusions as `files`.
    pub stylesheets: &'a [StyleFile],
    /// The custom properties of the whole tree, whatever `files` and
    /// `stylesheets` were narrowed to; none in a run over files alone.
    pub properties: Option<&'a Properties<'a>>,
    /// The config's `documents`: which Markdown is which, and where it may live.
    pub documents: &'a Documents,
    /// The config's `ownDomains`: hosts that are the repository's own.
    pub own_domains: &'a [String],
    /// Threads a check may spread its work over with `each` (#77); 1 runs it here.
    pub workers: usize,
    /// When the CLI read them from git: how old the documents are (#87, #89, #90).
    pub ages: Option<&'a Ages>,
    /// When the CLI read it from git: what changed under the documents (#19).
    pub history: Option<&'a History>,
}

/// When each file was first and last committed, and the moment that is
/// judged from, all in seconds since the epoch. Read from git by the CLI, as hotspots
/// are, so a check stays a function of what it is given; `now` is the
/// commit's own time, not the clock's, so a commit is judged the same on
/// every run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ages {
    pub now: i64,
    /// Repository-relative path → its first commit's time: how long a record
    /// has said what it says.
    pub first: BTreeMap<String, i64>,
    /// Repository-relative path → its last commit's time. A file git has no
    /// commit for is in neither map: it is new, so not old.
    pub last: BTreeMap<String, i64>,
}

impl Ages {
    /// Whole days from `then` to `now`.
    pub fn days_since(&self, then: i64) -> i64 {
        (self.now - then) / 86_400
    }
}

/// Since each document's last commit, what changed in the paths it names
/// (#19). Read from git by the CLI, as `Ages` are. Commits are numbered by
/// their place in one history, oldest first, so "after the document's last
/// commit" is a comparison of numbers; a commit that changed both a document
/// and a path is the document's, so it is not after it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct History {
    /// Document → the number of its last commit. One git has no commit for
    /// is new, so nothing has drifted under it.
    pub last: BTreeMap<String, usize>,
    /// Path → each commit that touched it after the earliest last commit of
    /// the documents that name it, oldest first.
    pub edits: BTreeMap<String, Vec<Edit>>,
    /// Path → its lines at its newest commit, blank lines left out: what a
    /// share of its lines is counted against.
    pub lines: BTreeMap<String, u64>,
}

/// One commit's change to one path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Edit {
    /// The commit's number in `History`.
    pub at: usize,
    /// Lines added and removed, whitespace ignored: 0 for a commit that only
    /// reformatted the file.
    pub lines: u64,
}

impl<'a> Ctx<'a> {
    /// A run over `files` alone, with no other files, documents or own domains.
    pub fn new(root: &'a Path, files: &'a [SourceFile]) -> Ctx<'a> {
        let (others, tree, skipped, own_domains) = (&[][..], &[][..], &[][..], &[][..]);
        let documents = &NO_DOCUMENTS;
        Ctx {
            root,
            files,
            others,
            tree,
            skipped,
            markdown: &[],
            stylesheets: &[],
            properties: None,
            documents,
            own_domains,
            workers: 1,
            ages: None,
            history: None,
        }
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
        self.read_matching(self.others, globs)
    }

    /// `read_others` over the whole tree: excluded files too.
    pub fn read_tree(&self, globs: &[String]) -> Vec<(String, String)> {
        self.read_matching(self.tree, globs)
    }

    /// Whether `rel` is a file or a folder in the tree, or under a folder the
    /// walk did not enter.
    pub fn present(&self, rel: &str) -> bool {
        let folder = format!("{rel}/");
        let file = self.tree.binary_search_by(|t| t.as_str().cmp(rel)).is_ok();
        let at = self.tree.partition_point(|t| *t < folder);
        let under = self.tree.get(at).is_some_and(|t| t.starts_with(&folder));
        file || under || self.skipped.iter().any(|s| rel.starts_with(&format!("{s}/")))
    }

    /// The Markdown file at `rel`, if the run read one there.
    pub fn markdown_at(&self, rel: &str) -> Option<&'a DocFile> {
        let markdown = self.markdown;
        markdown.binary_search_by(|d| d.rel.as_str().cmp(rel)).ok().and_then(|i| markdown.get(i))
    }

    fn read_matching(&self, paths: &[String], globs: &[String]) -> Vec<(String, String)> {
        let readable = |rel: &String| read_small(self.root, rel).map(|text| (rel.clone(), text));
        paths.iter().filter(|rel| matches_any(rel, globs)).filter_map(readable).collect()
    }

    /// Of the files that do not hold a test, each one's findings from `f`.
    pub fn runtime_findings(&self, f: impl Fn(&SourceFile) -> Vec<Finding>) -> Vec<Output> {
        self.files.iter().filter(|file| !file.is_test).flat_map(f).map(Output::Finding).collect()
    }
}
