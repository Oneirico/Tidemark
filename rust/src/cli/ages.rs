//! The documents' ages, read from git once for every check that weighs one,
//! as hotspots read their counts: a check runs no process. `decision-records`
//! (#87) counts a Proposed record from its first commit, `spec-folding`'s
//! `staleDays` (#90) and `doc-overlap`'s `orphanDays` (#89) from a file's
//! last. Read only when one of them will use them, and only the history of
//! the files they name.
use std::path::Path;

use crate::checks::context::Ages;
use crate::engine::config::{CheckSetting, Config};
use crate::git;

/// The ages, or `None` when no check asks for them or git cannot say: outside
/// a repository, or before its first commit, nothing is old. `records`: the
/// run reports the decision records' history (`--base`), so reads their ages.
pub(super) fn ages_for(root: &Path, config: &Config, only: Option<&[String]>, records: bool) -> Option<Ages> {
    let globs = wanted(config, only, records);
    if globs.is_empty() {
        return None;
    }
    let (now, times) = git::file_times(root, &globs).ok()?;
    let first = times.iter().map(|(path, (first, _))| (path.clone(), *first)).collect();
    let last = times.into_iter().map(|(path, (_, last))| (path, last)).collect();
    Some(Ages { now, first, last })
}

/// The moment a run is judged at (#34): HEAD's commit time, as for the ages,
/// so a commit's waivers expire the same on every run and on every machine.
/// `None` outside a repository or before its first commit.
pub(super) fn now(root: &Path) -> Option<i64> {
    git::file_times(root, &[]).ok().map(|(now, _)| now)
}

/// The globs whose history some enabled check will read.
fn wanted(config: &Config, only: Option<&[String]>, records: bool) -> Vec<String> {
    let on = |id: &str, setting: Option<&str>| {
        let named = only.is_none_or(|ids| ids.iter().any(|i| i == id));
        let CheckSetting::On { settings, .. } = config.check(id) else { return false };
        named && setting.is_none_or(|key| settings.contains_key(key))
    };
    let documents = &config.documents;
    let mut globs = Vec::new();
    if let Some(decisions) = documents.decisions.as_ref().filter(|_| records && on("decision-records", None)) {
        globs.extend(decisions.files.iter().cloned());
    }
    if let Some(changes) = documents.changes.as_ref().filter(|_| on("spec-folding", Some("staleDays"))) {
        globs.extend(changes.dirs.iter().map(|d| format!("{}/**", d.trim_end_matches('/'))));
    }
    if on("doc-overlap", Some("orphanDays")) {
        globs.extend(["**/*.md".to_owned(), "**/*.markdown".to_owned()]);
    }
    globs.sort();
    globs.dedup();
    globs
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::config::load_config;

    fn config(text: &str) -> Config {
        let root = std::env::temp_dir().join(format!("tidemark-ages-{}-{}", std::process::id(), text.len()));
        std::fs::create_dir_all(root.join(".tidemark")).unwrap();
        std::fs::write(root.join(".tidemark/config.json"), text).unwrap();
        let config = load_config(&root).unwrap();
        let _ = std::fs::remove_dir_all(&root);
        config
    }

    #[test]
    fn ages_are_not_read_without_stale_days_or_with_only_another_check() {
        let root = std::env::temp_dir().join(format!("tidemark-ages-{}", std::process::id()));
        std::fs::create_dir_all(root.join(".tidemark")).unwrap();
        let config = r#"{"checks": {"spec-folding": {"staleDays": 30}},
            "documents": {"changes": {"dirs": ["changes/*"], "deltas": ["specs/**"]}}}"#;
        std::fs::write(root.join(".tidemark/config.json"), config).unwrap();
        let asks = load_config(&root).unwrap();
        assert!(ages_for(&root, &asks, Some(&["size".to_owned()]), true).is_none(), "--only another check");
        assert!(ages_for(&root, &asks, None, true).is_none(), "not a repository");
        std::fs::write(root.join(".tidemark/config.json"), config.replace(r#"{"staleDays": 30}"#, "true")).unwrap();
        assert!(ages_for(&root, &load_config(&root).unwrap(), None, true).is_none(), "no staleDays");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn each_check_that_weighs_an_age_names_only_its_own_files() {
        let all = config(
            r#"{"checks": {"spec-folding": {"staleDays": 30}, "doc-overlap": {"orphanDays": 90}},
                "documents": {"decisions": {"files": ["docs/adr/*.md"]},
                              "changes": {"dirs": ["changes/*"], "deltas": ["specs/**"]}}}"#,
        );
        assert_eq!(wanted(&all, None, true), ["**/*.markdown", "**/*.md", "changes/*/**", "docs/adr/*.md"]);
        assert_eq!(wanted(&all, Some(&["decision-records".to_owned()]), true), ["docs/adr/*.md"]);
        // Without `orphanDays` or `staleDays`, only the records' history is
        // read, and only when the run reports it.
        let records = config(r#"{"documents": {"decisions": {"files": ["docs/adr/*.md"]}}}"#);
        assert_eq!(wanted(&records, None, true), ["docs/adr/*.md"]);
        assert!(wanted(&records, None, false).is_empty());
        assert!(wanted(&config("{}"), None, true).is_empty());
    }
}
