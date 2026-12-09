use std::path::PathBuf;
use std::process::Command;

use super::*;
use crate::checks::finding::Finding;
use crate::engine::config::load_config;
use crate::engine::run::{RunOptions, Tree, run_with};

/// A throwaway repository, gone when dropped.
struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Repo {
    fn new(name: &str) -> Repo {
        let root = std::env::temp_dir().join(format!("tidemark-drift-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let r = Repo(root);
        r.git(&["init", "-q", "-b", "main"]);
        r
    }

    fn git(&self, args: &[&str]) {
        let out = Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.test", "-c", "commit.gpgSign=false"])
            .args(args)
            .current_dir(&self.0)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    }

    fn commit(&self, files: &[(&str, &str)]) {
        for (rel, body) in files {
            let path = self.0.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, body).unwrap();
        }
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "--allow-empty", "-m", "c"]);
    }

    /// `doc-drift`'s findings, as `doc --file` keys, with the history the CLI reads.
    fn drift(&self) -> Vec<String> {
        let config = load_config(&self.0).unwrap();
        let options = RunOptions {
            only: Some(vec![ID.to_owned()]),
            history: history_for(&self.0, &config, None),
            within: git::repository_files(&self.0).unwrap(),
            ..RunOptions::default()
        };
        let run = run_with(&self.0, config, Tree::Disk, &options).unwrap();
        run.findings.iter().map(|f: &Finding| format!("{} {}", f.file, f.key)).collect()
    }
}

const README: &str = "# App\n\nThe entry is `src/a.js`; `src/b.js` helps.\n";

/// A body of 100 lines, the `i`th edit's own.
fn body(i: usize) -> String {
    (0..100).map(|n| if n == 0 { format!("export const v = {i};\n") } else { format!("const x{n} = {n};\n") }).collect()
}

#[test]
fn a_readme_left_behind_by_ten_commits_to_the_file_it_names_drifts() {
    let r = Repo::new("planted");
    r.commit(&[("README.md", README), ("src/a.js", &body(0)), ("src/b.js", "export {};\n")]);
    for i in 1..=10 {
        r.commit(&[("src/a.js", &body(i))]);
    }
    assert_eq!(r.drift(), ["README.md src/a.js"]);
    // A commit that touches the README, by one line, marks it read.
    r.commit(&[("README.md", &format!("{README}\nRead again.\n"))]);
    assert!(r.drift().is_empty());
}

#[test]
fn a_document_changed_in_the_same_commits_as_the_code_is_read() {
    let r = Repo::new("together");
    r.commit(&[("README.md", README), ("src/a.js", &body(0))]);
    for i in 1..=12 {
        r.commit(&[("src/a.js", &body(i)), ("README.md", &format!("{README}\n{i}\n"))]);
    }
    assert!(r.drift().is_empty());
}

#[test]
fn commits_that_only_reformat_the_named_file_do_not_count() {
    let r = Repo::new("whitespace");
    r.commit(&[("README.md", README), ("src/a.js", &body(0))]);
    for i in 1..=12 {
        let reindented: String = body(0).lines().map(|l| format!("{}{l}\n", " ".repeat(i))).collect();
        r.commit(&[("src/a.js", &format!("{reindented}{}", "\n".repeat(i)))]);
    }
    let history = history_for(&r.0, &load_config(&r.0).unwrap(), None).unwrap();
    assert_eq!(history.edits["src/a.js"].len(), 12, "the commits are read");
    assert!(history.edits["src/a.js"].iter().all(|e| e.lines == 0), "and weigh nothing");
    assert!(r.drift().is_empty());
}

#[test]
fn outside_a_repository_or_with_the_check_off_there_is_no_history() {
    let dir = std::env::temp_dir().join(format!("tidemark-drift-none-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("README.md"), README).unwrap();
    assert!(history_for(&dir, &load_config(&dir).unwrap(), None).is_none());
    let _ = std::fs::remove_dir_all(&dir);
    let r = Repo::new("off");
    r.commit(&[("README.md", README), ("src/a.js", &body(0))]);
    let config = load_config(&r.0).unwrap();
    assert!(history_for(&r.0, &config, None).is_some());
    assert!(history_for(&r.0, &config, Some(&["size".to_owned()])).is_none(), "--only another check");
    r.commit(&[(".tidemark/config.json", r#"{"checks": {"doc-drift": false}}"#)]);
    assert!(history_for(&r.0, &load_config(&r.0).unwrap(), None).is_none());
}

#[test]
fn a_change_is_counted_in_lines_whitespace_and_order_ignored() {
    assert_eq!(changed("a\nb\n", "a\nb\n"), 0);
    assert_eq!(changed("a b\n\n  c\n", "ab\nc\n\n"), 0, "spacing and blank lines");
    assert_eq!(changed("a\nb\n", "b\na\n"), 0, "a moved line");
    assert_eq!(changed("a\nb\n", "a\nc\n"), 2, "one line replaced: one out, one in");
    assert_eq!(changed("", "a\nb\nc\n"), 3);
}
