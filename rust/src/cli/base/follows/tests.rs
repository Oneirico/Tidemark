use std::path::PathBuf;
use std::process::Command;

use super::*;
use crate::checks::finding::Scope;

/// A throwaway repository, gone when dropped.
struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Repo {
    fn new(name: &str) -> Repo {
        let root = std::env::temp_dir().join(format!("tidemark-follows-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let r = Repo(root);
        r.git(&["init", "-q", "-b", "main"]);
        r
    }

    fn git(&self, args: &[&str]) -> String {
        let out = Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.test", "-c", "commit.gpgSign=false"])
            .args(args)
            .current_dir(&self.0)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    }

    fn commit(&self, files: &[(&str, String)]) -> String {
        for (rel, body) in files {
            let path = self.0.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, body).unwrap();
        }
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "--allow-empty", "-m", "c"]);
        self.git(&["rev-parse", "HEAD"])
    }

    /// The files as the run would hold them now.
    fn sources(&self, rels: &[&str]) -> Vec<SourceFile> {
        rels.iter().map(|rel| file(rel, &std::fs::read_to_string(self.0.join(rel)).unwrap())).collect()
    }
}

fn file(rel: &str, text: &str) -> SourceFile {
    let pack = crate::lang::pack_of(rel).unwrap();
    let is_test = rel.contains(".test.") || rel.contains("test_");
    SourceFile::new(rel.into(), rel.to_owned(), pack, is_test, Scope::Runtime, text.to_owned())
}

fn code(n: u32) -> String {
    format!("export const f = () => {n};\n")
}

fn test_of(name: &str, n: u32) -> String {
    format!("import {{ f }} from './a.js';\nit('{name}', () => {{\n  expect(f()).toBe({n});\n}});\n")
}

#[test]
fn a_test_regenerated_with_each_change_is_reported_and_one_touched_when_behaviour_changes_is_not() {
    let r = Repo::new("planted");
    let start = r.commit(&[
        ("src/a.js", code(1)),
        ("src/a.test.js", test_of("a", 1)),
        ("src/b.js", code(1)),
        ("src/b.test.js", test_of("b", 1)),
        ("src/c.js", code(1)),
        ("src/c.test.js", test_of("c", 1)),
    ]);
    for n in 2..=5 {
        // a: the test's expected value is rewritten to whatever the code now returns.
        // b: refactors the test need not see, then one change of behaviour it pins.
        // c: the test is renamed each time, its assertions left alone.
        let b = if n == 5 { code(9) } else { format!("{}// {n}\n", code(1)) };
        let mut files = vec![("src/a.js", code(n)), ("src/a.test.js", test_of("a", n)), ("src/b.js", b)];
        files.push(("src/c.js", format!("{}// {n}\n", code(1))));
        files.push(("src/c.test.js", test_of(&format!("c{n}"), 1)));
        if n == 5 {
            files.push(("src/b.test.js", test_of("b", 9)));
        }
        r.commit(&files);
    }
    let rels = ["src/a.js", "src/a.test.js", "src/b.js", "src/b.test.js", "src/c.js", "src/c.test.js"];
    let got = follows(&r.0, &start, &r.sources(&rels)).unwrap();
    let rows: Vec<(&str, &str, u32, u32)> =
        got.iter().map(|f| (f.test.as_str(), f.subject.as_str(), f.commits, f.followed)).collect();
    assert_eq!(rows, [("src/a.test.js", "src/a.js", 4, 4)]);
}

#[test]
fn a_subject_changed_too_few_times_says_nothing_and_a_merge_is_not_a_change() {
    let r = Repo::new("few");
    let start = r.commit(&[("src/a.js", code(1)), ("src/a.test.js", test_of("a", 1))]);
    r.commit(&[("src/a.js", code(2)), ("src/a.test.js", test_of("a", 2))]);
    r.git(&["checkout", "-q", "-b", "side"]);
    r.commit(&[("src/a.js", code(3)), ("src/a.test.js", test_of("a", 3))]);
    r.git(&["checkout", "-q", "main"]);
    r.commit(&[("README.md", "x\n".to_owned())]);
    r.git(&["-c", "user.name=t", "-c", "user.email=t@example.test", "merge", "-q", "--no-edit", "side"]);
    let rels = ["src/a.js", "src/a.test.js"];
    assert!(follows(&r.0, &start, &r.sources(&rels)).unwrap().is_empty(), "two commits are not a habit");
    let history = git::touches_since(&r.0, &start).unwrap();
    assert_eq!(history.iter().filter(|c| c.contains_key("src/a.js")).count(), 2, "the merge repeats its side");
}

#[test]
fn a_test_names_its_subject_by_its_name_nearest_first_and_two_as_near_are_none() {
    let sources = [
        file("src/x/a.js", ""),
        file("src/y/a.js", ""),
        file("src/x/__tests__/a.test.js", ""),
        file("test/a.test.js", ""),
        file("pkg/test_calc.py", ""),
        file("pkg/calc.py", ""),
        file("pkg/calc.js", ""),
    ];
    let subject = |i: usize| subject_of(&sources[i], &sources).map(|f| f.rel.as_str());
    assert_eq!(subject(2), Some("src/x/a.js"));
    assert_eq!(subject(3), None, "src/x/a.js and src/y/a.js are as near to test/");
    assert_eq!(subject(4), Some("pkg/calc.py"), "the same language only");
    assert_eq!(tested_stem("src/a.spec.ts"), Some("a"));
    assert_eq!(tested_stem("src/a_test.jl"), Some("a"));
    assert_eq!(tested_stem("src/tests.rs"), None);
    assert_eq!(tested_stem("src/test_.py"), None);
}

#[test]
fn nine_in_ten_of_three_or_more_commits_follows_and_less_does_not() {
    assert!(follows_code(3, 3) && follows_code(10, 9) && follows_code(20, 18));
    assert!(!follows_code(2, 2) && !follows_code(10, 8) && !follows_code(4, 3));
}
