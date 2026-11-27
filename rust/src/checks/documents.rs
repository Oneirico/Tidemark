//! A repository's document conventions (#86, ADR-0003 §7): which Markdown
//! files are decision records, specs and changes, and the words its records
//! use for a status. Read by the engine from `documents` in
//! `.tidemark/config.json`; the document checks (#87–#91) are given it. Every
//! layout is the repository's to name: nothing here knows one.
use crate::checks::glob::matches_any;

/// What a decision record's status means, whatever word a repository uses.
/// The classes of MADR and of Nygard's records.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    Proposed,
    Accepted,
    Rejected,
    Deprecated,
    Superseded,
}

impl Status {
    pub const ALL: [Status; 5] =
        [Status::Proposed, Status::Accepted, Status::Rejected, Status::Deprecated, Status::Superseded];

    /// The key in `statuses`, and the default word for the class.
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Proposed => "proposed",
            Status::Accepted => "accepted",
            Status::Rejected => "rejected",
            Status::Deprecated => "deprecated",
            Status::Superseded => "superseded",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decisions {
    pub files: Vec<String>,
    /// A regular expression over a record's file name whose one group is its
    /// number: what makes two records the same number.
    pub number: Option<String>,
    /// The field (front matter key or `**Key:**` line) that holds the status.
    pub status_field: String,
    /// Per class, the words that mean it; a class the file leaves out keeps
    /// its own name as its one word.
    pub statuses: Vec<(Status, Vec<String>)>,
}

impl Decisions {
    pub fn new(files: Vec<String>) -> Decisions {
        let statuses = Status::ALL.iter().map(|s| (*s, vec![s.as_str().to_owned()])).collect();
        Decisions { files, number: None, status_field: "Status".to_owned(), statuses }
    }

    /// The class a status value names: the longest word it starts with,
    /// ignoring case, so `Proposed — implemented` is proposed and
    /// `Partially superseded by ADR-9` can be told from `Superseded`.
    pub fn status_of(&self, value: &str) -> Option<Status> {
        self.leading(value).map(|(status, _)| status)
    }

    /// `status_of`, with what follows the word: `Superseded by ADR-9` is
    /// superseded, then ` by ADR-9`.
    pub fn leading(&self, value: &str) -> Option<(Status, String)> {
        let value = value.trim().to_lowercase();
        let rest = |word: &str| {
            let word = word.to_lowercase();
            value.strip_prefix(word.as_str()).filter(|rest| !rest.starts_with(char::is_alphanumeric)).map(str::to_owned)
        };
        self.statuses
            .iter()
            .flat_map(|(status, words)| words.iter().filter_map(move |w| Some((w.chars().count(), *status, rest(w)?))))
            .max_by_key(|(len, _, _)| *len)
            .map(|(_, status, rest)| (status, rest))
    }
}

/// Spec changes that live in a folder each until they are archived.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    /// Globs a live change's directory matches.
    pub dirs: Vec<String>,
    /// Globs an archived change's directory matches.
    pub archived: Vec<String>,
    /// Inside a change's directory, the files that change a spec.
    pub deltas: Vec<String>,
}

/// One change a file belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub dir: String,
    pub archived: bool,
}

impl Changes {
    /// The change `path` is part of: the shortest directory above it that a
    /// glob names. A directory that holds archived changes is not one itself.
    pub fn change_of(&self, path: &str) -> Option<Change> {
        let dirs: Vec<&str> = path.match_indices('/').filter_map(|(i, _)| path.get(..i)).collect();
        if let Some(dir) = dirs.iter().find(|d| matches_any(d, &self.archived)) {
            return Some(Change { dir: (*dir).to_owned(), archived: true });
        }
        let holds_archive = |d: &str| matches_any(&format!("{d}/-"), &self.archived);
        let dir = dirs.iter().find(|d| matches_any(d, &self.dirs) && !holds_archive(d))?;
        Some(Change { dir: (*dir).to_owned(), archived: false })
    }

    /// Whether `path`, inside `change`, changes a spec.
    pub fn is_delta(&self, change: &Change, path: &str) -> bool {
        self.is_delta_in(&change.dir, path)
    }

    /// `is_delta`, for the change whose folder is `dir`.
    pub fn is_delta_in(&self, dir: &str, path: &str) -> bool {
        path.strip_prefix(dir)
            .and_then(|rest| rest.strip_prefix('/'))
            .is_some_and(|inside| matches_any(inside, &self.deltas))
    }
}

/// Where Markdown may live (#88): the closed list `doc-homes` holds every
/// Markdown file to, and the write hook every new one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Homes {
    /// Globs of the folders and files a person writes Markdown in.
    pub files: Vec<String>,
    /// Globs of the Markdown a generator writes: allowed where it lands.
    pub generated: Vec<String>,
}

impl Homes {
    pub fn allows(&self, path: &str) -> bool {
        matches_any(path, &self.files) || matches_any(path, &self.generated)
    }
}

/// Whether `path` is a Markdown file: what the document checks read.
pub fn is_markdown(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase();
    name.ends_with(".md") || name.ends_with(".markdown")
}

/// `documents` in the config. Absent, a repository has no documents the
/// checks know the kind of.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Documents {
    pub decisions: Option<Decisions>,
    /// Globs of the specs: the current truth a change is folded into.
    pub specs: Vec<String>,
    pub changes: Option<Changes>,
    /// Absent, Markdown may live anywhere.
    pub homes: Option<Homes>,
}

/// A repository without `documents`: what a check run on files alone is given.
pub static NO_DOCUMENTS: Documents = Documents { decisions: None, specs: Vec::new(), changes: None, homes: None };

impl Documents {
    pub fn is_decision(&self, path: &str) -> bool {
        self.decisions.as_ref().is_some_and(|d| matches_any(path, &d.files))
    }

    pub fn is_spec(&self, path: &str) -> bool {
        matches_any(path, &self.specs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owned(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn a_status_is_its_longest_word_and_a_word_is_whole() {
        let mut d = Decisions::new(owned(&["docs/arch/adr-*.md"]));
        assert_eq!(d.status_of("Proposed — implemented behind a flag"), Some(Status::Proposed));
        assert_eq!(d.status_of("  accepted"), Some(Status::Accepted));
        assert_eq!(d.status_of("Superseded by ADR-0003"), Some(Status::Superseded));
        // The nearest misses: a longer word that starts the same, and another word.
        assert_eq!(d.status_of("Proposedly"), None);
        assert_eq!(d.status_of("Draft"), None);
        d.statuses = vec![
            (Status::Proposed, owned(&["Draft"])),
            (Status::Superseded, owned(&["Partially superseded", "Partially"])),
        ];
        assert_eq!(d.status_of("draft"), Some(Status::Proposed));
        assert_eq!(d.status_of("Partially superseded by ADR-9"), Some(Status::Superseded));
        assert_eq!(d.status_of("Proposed"), None, "the file's words replace the class's");
    }

    #[test]
    fn a_file_belongs_to_the_change_whose_folder_a_glob_names() {
        let c = Changes {
            dirs: owned(&["openspec/changes/*"]),
            archived: owned(&["openspec/changes/archive/*"]),
            deltas: owned(&["specs/**/spec.md"]),
        };
        let live = c.change_of("openspec/changes/0042-x/specs/billing/spec.md").unwrap();
        assert_eq!(live, Change { dir: "openspec/changes/0042-x".into(), archived: false });
        assert!(c.is_delta(&live, "openspec/changes/0042-x/specs/billing/spec.md"));
        assert!(!c.is_delta(&live, "openspec/changes/0042-x/proposal.md"));
        let old = c.change_of("openspec/changes/archive/2026-10-01-y/proposal.md").unwrap();
        assert_eq!(old, Change { dir: "openspec/changes/archive/2026-10-01-y".into(), archived: true });
        // The archive folder's own README is in no change; nor is a spec.
        assert_eq!(c.change_of("openspec/changes/archive/README.md"), None);
        assert_eq!(c.change_of("openspec/specs/billing/spec.md"), None);
        assert_eq!(c.change_of("openspec/changes/README.md"), None);
    }
}
