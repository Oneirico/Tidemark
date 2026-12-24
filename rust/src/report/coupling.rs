//! Files that change together (#147), in text and Markdown; the JSON is
//! `Coupling` as it is.
use serde::Serialize;

use super::escape::escape;
use super::{HotWindow, plural};

/// What the window's commits say of files that change together.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Coupling {
    /// The commits counted: not a merge, nor a sweep.
    pub commits: u32,
    /// The commits left out for touching more than `max_files` paths.
    pub sweeps: u32,
    pub max_files: usize,
    pub min_commits: u32,
    /// A share of each file's own commits, 0 to 1.
    pub min_share: f64,
    /// Why nothing was counted, when nothing could be.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub not_counted: Option<&'static str>,
    /// Strongest first.
    pub pairs: Vec<Pair>,
}

impl Coupling {
    /// Nothing counted yet; `min_share` in percent.
    pub fn new(max_files: usize, min_commits: u32, min_share: u32) -> Coupling {
        let min_share = f64::from(min_share) / 100.0;
        Coupling { commits: 0, sweeps: 0, max_files, min_commits, min_share, not_counted: None, pairs: Vec::new() }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Pair {
    /// The commits that changed both.
    pub commits: u32,
    pub files: [Coupled; 2],
    /// `import`, `indirect` (through one file), `none`, or `unknown` where
    /// the graph follows no imports.
    pub link: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub through: Option<String>,
}

/// One file of a pair.
#[derive(Clone, Debug, Serialize)]
pub struct Coupled {
    pub file: String,
    /// The commits that changed it, of those counted.
    pub commits: u32,
    /// The share of them that changed the other file too, 0 to 1.
    pub share: f64,
}

impl Coupled {
    pub fn new(file: &str, both: u32, commits: u32) -> Coupled {
        let share = (f64::from(both) * 100.0 / f64::from(commits.max(1))).round() / 100.0;
        Coupled { file: file.to_owned(), commits, share }
    }
}

/// How many pairs of each kind a person is shown; the JSON lists them all.
const TOP: usize = 10;

/// The kinds shown, the hidden ones first. A pair an import joins is counted
/// in a line of its own: the code already says that they belong together.
const KINDS: [(&str, &str); 3] = [
    ("none", "no import between them"),
    ("indirect", "joined only through a third file"),
    ("unknown", "import not known: Tidemark does not follow the imports of one of them, or cannot tell"),
];

fn percent(share: f64) -> String {
    format!("{:.0} %", share * 100.0)
}

/// What was counted, in a sentence.
fn head(c: &Coupling, window: HotWindow) -> String {
    let over = format!("files that change together in {} (since {})", window.since, window.from);
    if let Some(why) = c.not_counted {
        return format!("{over}: not counted — {why}");
    }
    let ending = plural(usize::try_from(c.commits).unwrap_or(usize::MAX));
    let none = if c.pairs.is_empty() { "none; " } else { "" };
    format!(
        "{over} — {none}{} commit{ending} counted, {} of more than {} files left out; a pair has {} commits or more, \
         {} or more of each file's; report only",
        c.commits,
        c.sweeps,
        c.max_files,
        c.min_commits,
        percent(c.min_share)
    )
}

/// The pairs of one kind, strongest first, and how many are not shown.
fn of_kind<'c>(c: &'c Coupling, link: &str) -> (Vec<&'c Pair>, usize) {
    let mut pairs: Vec<&Pair> = c.pairs.iter().filter(|p| p.link == link).collect();
    let more = pairs.len().saturating_sub(TOP);
    pairs.truncate(TOP);
    (pairs, more)
}

/// The pairs an import joins, as a count.
fn joined(c: &Coupling) -> Option<String> {
    let n = c.pairs.iter().filter(|p| p.link == "import").count();
    let verb = if n == 1 { "is" } else { "are" };
    (n > 0).then(|| format!("{n} pair{} that an import joins {verb} listed only in `--format json`", plural(n)))
}

pub(super) fn coupling_text(c: &Coupling, window: HotWindow) -> Vec<String> {
    let mut lines = vec![format!("\n{}", head(c, window))];
    for (link, title) in KINDS {
        let (pairs, more) = of_kind(c, link);
        if pairs.is_empty() {
            continue;
        }
        lines.push(format!("  {title}"));
        for p in pairs {
            let [a, b] = &p.files;
            let through = p.through.as_ref().map(|t| format!("  (through {t})")).unwrap_or_default();
            let (x, y) = (percent(a.share), percent(b.share));
            lines.push(format!("  {:>5} commits  {x:>5} {y:>5}  {} · {}{through}", p.commits, a.file, b.file));
        }
        if more > 0 {
            lines.push(format!("        …and {more} more in --format json"));
        }
    }
    lines.extend(joined(c).map(|j| format!("  {j}")));
    lines
}

pub(super) fn coupling_markdown(c: &Coupling, window: HotWindow) -> Vec<String> {
    let mut lines = vec![String::new(), format!("**Change coupling:** {}", escape(&head(c, window)))];
    for (link, title) in KINDS {
        let (pairs, more) = of_kind(c, link);
        if pairs.is_empty() {
            continue;
        }
        lines.extend([String::new(), format!("{}:", escape(title)), String::new()]);
        lines.extend(["| Commits | File | Changes with |".to_owned(), "|---:|---|---|".to_owned()]);
        for p in pairs {
            let [a, b] = &p.files;
            let cell = |f: &Coupled| format!("{} ({})", escape(&f.file), percent(f.share));
            let through = p.through.as_ref().map(|t| format!(", through {}", escape(t))).unwrap_or_default();
            lines.push(format!("| {} | {} | {}{through} |", p.commits, cell(a), cell(b)));
        }
        if more > 0 {
            lines.push(format!("\n…and {more} more in `--format json`."));
        }
    }
    lines.extend(joined(c).into_iter().flat_map(|j| [String::new(), format!("{j}.")]));
    lines
}

#[cfg(test)]
mod tests;
