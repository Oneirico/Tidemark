use std::path::PathBuf;
use std::process::Command;

use super::*;
use crate::engine::config::load_config;
use crate::engine::run::{RunOptions, run_checks};

/// A throwaway repository, gone when dropped.
struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Repo {
    fn new(name: &str) -> Repo {
        let root = std::env::temp_dir().join(format!("tidemark-records-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let r = Repo(root);
        r.git(&["init", "-q", "-b", "main"], "2026-01-01T00:00:00Z");
        r
    }

    fn git(&self, args: &[&str], date: &str) -> String {
        let out = Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.test", "-c", "commit.gpgSign=false"])
            .args(args)
            .current_dir(&self.0)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_COMMITTER_DATE", date)
            .env("GIT_AUTHOR_DATE", date)
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    }

    fn commit(&self, date: &str, files: &[(&str, &str)]) -> String {
        for (rel, body) in files {
            let path = self.0.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, body).unwrap();
        }
        self.git(&["add", "-A"], date);
        self.git(&["commit", "-q", "--allow-empty", "-m", "c"], date);
        self.git(&["rev-parse", "HEAD"], date)
    }
}

const CONFIG: &str = r#"{ "documents": { "decisions": { "files": ["docs/adr/*.md"] } },
  "checks": { "decision-records": { "acceptedAtOnce": 2 } } }"#;
const PROPOSED: &str = "# A decision\n\n**Status:** Proposed\n";
const ACCEPTED: &str = "# A decision\n\n**Status:** Accepted\n";

#[test]
fn an_old_proposed_record_and_a_commit_that_accepts_many_are_reported_and_a_recent_one_is_not() {
    let r = Repo::new("ages");
    let [a, b, c, d, e, f] = ["a", "b", "c", "d", "e", "f"].map(|n| format!("docs/adr/{n}.md"));
    let old: Vec<(&str, &str)> = [&a, &b, &c, &f].iter().map(|p| (p.as_str(), PROPOSED)).collect();
    r.commit("2026-01-01T00:00:00Z", &[[(".tidemark/config.json", CONFIG)].as_slice(), &old].concat());
    let base = r.commit("2026-03-01T00:00:00Z", &[(&d, PROPOSED)]);
    // Two flipped at once, one written Accepted (never flipped), one Proposed with more words.
    let still = "# A decision\n\n**Status:** Proposed — still under review\n";
    let blanket = r.commit("2026-03-10T00:00:00Z", &[(&a, still), (&b, ACCEPTED), (&c, ACCEPTED), (&e, ACCEPTED)]);
    // One flipped alone is a decision.
    r.commit("2026-03-11T00:00:00Z", &[(&f, ACCEPTED)]);
    let config = load_config(&r.0).unwrap();
    let only = |id: &str| RunOptions { only: Some(vec![id.to_owned()]), ..RunOptions::default() };
    let run = run_checks(&r.0, &only(ID)).unwrap();
    let ages = crate::cli::ages::ages_for(&r.0, &config, None, true);
    assert!(ages.is_some(), "the records' ages are read for a run that reports them");
    let got = records(&r.0, &base, &run, ages.as_ref()).unwrap().unwrap();
    // `a` has been Proposed for 69 days; `d`, for 10, is under review.
    assert_eq!(got.proposed, [StaleRecord { file: a.clone(), days: 69 }]);
    assert_eq!(got.accepted_at_once, [Batch { commit: blanket, files: vec![b.clone(), c.clone()] }]);
    // Not run, or no records: nothing to say.
    assert_eq!(records(&r.0, &base, &run_checks(&r.0, &only("size")).unwrap(), ages.as_ref()).unwrap(), None);
    let mut bare = run_checks(&r.0, &only(ID)).unwrap();
    bare.markdown.clear();
    assert_eq!(records(&r.0, &base, &bare, ages.as_ref()).unwrap(), None);
    // Without git's ages nothing is stale, and a blanket acceptance still shows.
    let blind = records(&r.0, &base, &run, None).unwrap().unwrap();
    assert!(blind.proposed.is_empty() && blind.accepted_at_once.len() == 1);
}
