//! The files' ages, read from git for `spec-folding`'s `staleDays` (#90), as
//! hotspots read their counts: a check runs no process. Read only when a check
//! will use them, and only the history of the change folders.
use std::path::Path;

use crate::checks::context::Ages;
use crate::engine::config::{CheckSetting, Config};
use crate::git;

const CHECK: &str = "spec-folding";

/// The ages, or `None` when no check asks for them or git cannot say: outside
/// a repository, or before its first commit, nothing is stale.
pub(super) fn ages_for(root: &Path, config: &Config, only: Option<&[String]>) -> Option<Ages> {
    if only.is_some_and(|ids| !ids.iter().any(|id| id == CHECK)) {
        return None;
    }
    let CheckSetting::On { settings, .. } = config.check(CHECK) else { return None };
    settings.get("staleDays")?;
    let dirs = &config.documents.changes.as_ref()?.dirs;
    let (now, last) = git::last_commits(root, dirs).ok()?;
    Some(Ages { now, last })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::config::load_config;

    #[test]
    fn ages_are_not_read_without_stale_days_or_with_only_another_check() {
        let root = std::env::temp_dir().join(format!("tidemark-ages-{}", std::process::id()));
        std::fs::create_dir_all(root.join(".tidemark")).unwrap();
        let config = r#"{"checks": {"spec-folding": {"staleDays": 30}},
            "documents": {"changes": {"dirs": ["changes/*"], "deltas": ["specs/**"]}}}"#;
        std::fs::write(root.join(".tidemark/config.json"), config).unwrap();
        let asks = load_config(&root).unwrap();
        assert!(ages_for(&root, &asks, Some(&["size".to_owned()])).is_none(), "--only another check");
        assert!(ages_for(&root, &asks, None).is_none(), "not a repository");
        std::fs::write(root.join(".tidemark/config.json"), config.replace(r#"{"staleDays": 30}"#, "true")).unwrap();
        assert!(ages_for(&root, &load_config(&root).unwrap(), None).is_none(), "no staleDays");
        let _ = std::fs::remove_dir_all(&root);
    }
}
