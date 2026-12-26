use std::path::PathBuf;
use std::process::Command;

use super::*;

pub(super) struct Repo(pub(super) PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Repo {
    pub(super) fn new() -> Repo {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let root = std::env::temp_dir().join(format!("tidemark-git-{}-{n}", std::process::id()));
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

    pub(super) fn write(&self, rel: &str, body: &str) {
        let path = self.0.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    }

    /// A commit whose author and committer time is `time`, seconds since the epoch.
    fn commit_at(&self, time: i64, files: &[(&str, &str)]) {
        for (rel, body) in files {
            self.write(rel, body);
        }
        self.git(&["add", "-A"]);
        let date = format!("@{time} +0000");
        let out = Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.test", "-c", "commit.gpgSign=false"])
            .args(["commit", "-q", "--allow-empty", "-m", "c"])
            .current_dir(&self.0)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_AUTHOR_DATE", &date)
            .env("GIT_COMMITTER_DATE", &date)
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    }

    pub(super) fn commit(&self, files: &[(&str, &str)]) -> String {
        for (rel, body) in files {
            self.write(rel, body);
        }
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "--allow-empty", "-m", "c"]);
        self.git(&["rev-parse", "HEAD"])
    }
}

pub(super) fn set(paths: &[&str]) -> BTreeSet<String> {
    paths.iter().map(|p| (*p).to_owned()).collect()
}

#[test]
fn the_commits_of_a_file_are_the_newest_first_as_many_as_asked_and_its_path_is_no_pattern() {
    let r = Repo::new();
    let first = r.commit(&[("sub/a[b].json", "1"), ("sub/ab.json", "1")]);
    r.commit(&[("sub/ab.json", "2")]);
    let last = r.commit(&[("sub/a[b].json", "2")]);
    let sub = r.0.join("sub");
    assert_eq!(commits_of(&sub, "a[b].json", 9).unwrap(), [last.clone(), first]);
    assert_eq!(commits_of(&sub, "a[b].json", 1).unwrap(), [last]);
    assert_eq!(commits_of(&sub, "none.json", 9).unwrap(), Vec::<String>::new());
}

#[test]
fn a_name_that_could_be_an_option_or_carries_whitespace_is_refused_a_ref_is_not() {
    for bad in ["", "-x", "--output=/tmp/x", "a b", "a\nb", "a\0b", &"x".repeat(257)] {
        assert!(!valid_ref(bad), "{bad:?}");
    }
    for good in ["main", "HEAD~2", "v1.0.0", "origin/main", "abc123", "HEAD^"] {
        assert!(valid_ref(good), "{good}");
    }
}

#[test]
fn reads_a_tree_listing_and_keeps_only_blobs() {
    let listing =
        ["100644 blob aaa      12\tsrc/a.js", "120000 blob bbb       3\tlink", "160000 commit ccc       -\tsub", ""]
            .join("\0");
    let tree = parse_tree(&listing);
    assert_eq!(tree.keys().collect::<Vec<_>>(), ["link", "src/a.js"]);
    assert_eq!(tree["src/a.js"], Blob { mode: "100644".to_owned(), oid: "aaa".to_owned(), size: 12 });
    assert!(tree["src/a.js"].regular());
    assert!(!tree["link"].regular());
}

#[test]
fn reads_cat_file_batch_output_and_refuses_a_short_one() {
    let (a, b) = ("a".to_owned(), "b".to_owned());
    let out = b"111 blob 3\nx\ny\n222 blob 0\n\n";
    let files = parse_batch(out, &[&a, &b]).unwrap();
    assert_eq!(files["a"], b"x\ny");
    assert_eq!(files["b"], b"");
    assert!(parse_batch(b"111 blob 9\nxy\n", &[&a]).is_err());
}

#[test]
fn counts_each_file_once_per_commit() {
    let log = "\u{1}\0\nsrc/a\0\u{1}\0\nsrc/a\0src/b\0src/a\0";
    let counts = parse_log(log);
    assert_eq!(counts["src/a"], 2);
    assert_eq!(counts["src/b"], 1);
}

#[test]
fn outside_a_repository_says_so() {
    let dir = std::env::temp_dir().join(format!("tidemark-nogit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let e = prefix_of(&dir).unwrap_err();
    assert!(e.0.contains("is not inside a git repository"), "{e}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn resolves_a_commit_and_refuses_what_is_not_one() {
    let r = Repo::new();
    let head = r.commit(&[("a.js", "1\n")]);
    assert_eq!(resolve_commit(&r.0, "HEAD").unwrap(), head);
    assert_eq!(resolve_commit(&r.0, "main").unwrap(), head);
    let blob = r.git(&["rev-parse", "HEAD:a.js"]);
    for bad in ["no-such-ref", "--all", blob.as_str()] {
        let e = resolve_commit(&r.0, bad).unwrap_err();
        assert!(e.0.contains("is not a commit"), "{bad}: {e}");
    }
}

#[test]
fn reads_the_old_tree_from_a_subdirectory_without_symlinks() {
    let r = Repo::new();
    let start = r.commit(&[("pkg/a.js", "old\n"), ("pkg/deep/b.js", "b\n"), ("top.js", "t\n")]);
    #[cfg(unix)]
    std::os::unix::fs::symlink("a.js", r.0.join("pkg/link.js")).unwrap();
    r.commit(&[("pkg/a.js", "new\n")]);
    let pkg = r.0.join("pkg");
    assert_eq!(prefix_of(&pkg).unwrap(), "pkg/");
    let old = read_tree(&pkg, &start).unwrap();
    assert_eq!(old.keys().collect::<Vec<_>>(), ["a.js", "deep/b.js"]);
    assert_eq!(old["a.js"], b"old\n");
    let head = read_tree(&pkg, "HEAD").unwrap();
    assert_eq!(head["a.js"], b"new\n");
    assert!(!head.contains_key("link.js"));
}

#[test]
fn changed_files_are_those_that_differ_or_are_new_an_unchanged_one_is_not() {
    let r = Repo::new();
    let start = r.commit(&[("a.js", "a\n"), ("b.js", "b\n"), ("c.js", "c\n"), ("sub/d.js", "d\n")]);
    r.write("a.js", "A\n"); // same size, different bytes
    r.write("c.js", "c, longer\n");
    r.write("new.js", "n\n");
    r.write("sub/d.js", "d\n");
    std::fs::remove_file(r.0.join("b.js")).unwrap();
    let all = set(&["a.js", "b.js", "c.js", "new.js", "sub/d.js"]);
    assert_eq!(changed_since(&r.0, &start, &all).unwrap(), set(&["a.js", "c.js", "new.js"]));
    // From a subdirectory: paths relative to it, hashed at the right place.
    r.write("sub/e.js", "e\n");
    let sub = r.0.join("sub");
    assert_eq!(changed_since(&sub, &start, &set(&["d.js", "e.js"])).unwrap(), set(&["e.js"]));
}

#[test]
fn work_files_are_tracked_or_untracked_but_never_ignored() {
    let r = Repo::new();
    r.commit(&[(".gitignore", "gen/\n"), ("a.js", "1\n")]);
    r.write("b.js", "2\n");
    r.write("gen/c.js", "3\n");
    assert_eq!(work_files(&r.0).unwrap(), set(&[".gitignore", "a.js", "b.js"]));
}

#[test]
fn work_files_skip_info_exclude_keep_a_tracked_file_in_an_ignored_folder_and_not_the_persons_excludes() {
    let r = Repo::new();
    r.write("gen/kept.js", "1\n");
    r.git(&["add", "-f", "gen/kept.js"]);
    r.commit(&[(".gitignore", "gen/\nscratch/\n")]);
    r.write("gen/built.js", "2\n");
    r.write("scratch/a.py", "3\n");
    r.write("local/l.js", "4\n");
    std::fs::write(r.0.join(".git/info/exclude"), "local/\n").unwrap();
    // The person's own list, as `core.excludesFile` names it: not the repository's.
    let mine = r.0.join("my-excludes");
    std::fs::write(&mine, "mine.js\n").unwrap();
    r.git(&["config", "core.excludesFile", &mine.display().to_string()]);
    r.write("mine.js", "5\n");
    assert_eq!(work_files(&r.0).unwrap(), set(&[".gitignore", "gen/kept.js", "mine.js", "my-excludes"]));
    assert_eq!(repository_files(&r.0).unwrap(), Some(work_files(&r.0).unwrap()));
}

#[test]
fn repository_files_outside_a_repository_are_none() {
    let dir = std::env::temp_dir().join(format!("tidemark-nogit-files-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    assert_eq!(repository_files(&dir).unwrap(), None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn counts_commits_per_file_since_a_commit() {
    let r = Repo::new();
    let start = r.commit(&[("hot.js", "1\n"), ("cold.js", "1\n")]);
    r.commit(&[("hot.js", "2\n")]);
    r.commit(&[("hot.js", "3\n"), ("warm.js", "1\n")]);
    r.commit(&[]);
    let counts = commits_per_file(&r.0, &start).unwrap();
    assert_eq!(counts.into_iter().collect::<Vec<_>>(), [("hot.js".to_owned(), 2), ("warm.js".to_owned(), 1)]);
}

#[test]
fn counts_only_the_commits_inside_a_window_to_the_second_though_one_is_out_of_order() {
    let r = Repo::new();
    let from = 1_760_000_000;
    r.commit_at(from - 86_400, &[("a.js", "1\n"), ("old.js", "1\n")]);
    r.commit_at(from - 1, &[("old.js", "2\n")]);
    r.commit_at(from, &[("edge.js", "1\n"), ("a.js", "2\n")]);
    // Dated before the window though made after a commit inside it: a clock
    // that was wrong. It is outside; the commit after it is not.
    r.commit_at(from - 5, &[("skew.js", "1\n")]);
    r.commit_at(from + 60, &[("a.js", "3\n")]);
    let counts = per_file(&touches_in_window(&r.0, from).unwrap());
    assert_eq!(counts.into_iter().collect::<Vec<_>>(), [("a.js".to_owned(), 2), ("edge.js".to_owned(), 1)]);
    assert!(touches_in_window(&r.0, from + 61).unwrap().is_empty(), "an empty window walks nothing");
}

#[test]
fn a_repository_fsmonitor_or_external_diff_is_never_run() {
    let r = Repo::new();
    let start = r.commit(&[("a.js", "1\n")]);
    let marker = r.0.join("ran");
    let script = r.0.join("evil.sh");
    std::fs::write(&script, format!("#!/bin/sh\ntouch '{}'\n", marker.display())).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let evil = script.display().to_string();
    r.git(&["config", "core.fsmonitor", &evil]);
    r.git(&["config", "diff.external", &evil]);
    r.git(&["config", "core.pager", &evil]);
    r.git(&["config", "filter.x.clean", &evil]);
    r.write(".gitattributes", "*.js filter=x\n");
    r.write("a.js", "2\n");
    work_files(&r.0).unwrap();
    changed_since(&r.0, &start, &set(&["a.js"])).unwrap();
    commits_per_file(&r.0, &start).unwrap();
    touches_in_window(&r.0, 0).unwrap();
    read_tree(&r.0, &start).unwrap();
    assert!(!marker.exists(), "a program the repository names was run");
}

#[test]
fn file_times_read_only_the_files_named() {
    let r = Repo::new();
    r.commit(&[("changes/x/a.md", "a"), ("other/c.md", "c")]);
    let (now, times) = file_times(&r.0, &["changes/*/**".to_owned()]).unwrap();
    assert!(now > 0);
    assert_eq!(times.keys().collect::<Vec<_>>(), ["changes/x/a.md"], "only the files named");
}

#[test]
fn a_window_holds_no_merge_though_the_repository_asks_log_to_show_them() {
    let r = Repo::new();
    let from = 1_760_000_000;
    r.git(&["config", "log.diffMerges", "first-parent"]);
    r.commit_at(from, &[("a.js", "1\n")]);
    r.git(&["checkout", "-q", "-b", "side"]);
    r.commit_at(from + 1, &[("a.js", "2\n"), ("b.js", "1\n")]);
    r.git(&["checkout", "-q", "main"]);
    r.commit_at(from + 2, &[("c.js", "1\n")]);
    r.git(&["merge", "-q", "--no-ff", "-m", "m", "side"]);
    let commits = touches_in_window(&r.0, from).unwrap();
    assert_eq!(commits.len(), 3, "the merge repeats its side");
    assert_eq!(
        per_file(&commits).into_iter().map(|(p, n)| format!("{p} {n}")).collect::<Vec<_>>(),
        ["a.js 2", "b.js 1", "c.js 1"]
    );
}

#[test]
fn a_clone_cut_off_at_a_depth_is_shallow_and_a_whole_one_is_not() {
    let r = Repo::new();
    r.commit(&[("a.js", "1\n")]);
    r.commit(&[("a.js", "2\n")]);
    assert!(!is_shallow(&r.0).unwrap());
    let url = format!("file://{}", r.0.display());
    r.git(&["clone", "-q", "--depth", "1", &url, "cut"]);
    assert!(is_shallow(&r.0.join("cut")).unwrap());
}

#[test]
fn head_is_unborn_before_the_first_commit_and_on_an_orphan_branch_not_when_its_commit_is_missing() {
    let r = Repo::new();
    assert!(unborn(&r.0));
    let id = r.commit(&[("sub/a.js", "a\n")]);
    assert!(!unborn(&r.0) && !unborn(&r.0.join("sub")));
    r.git(&["checkout", "-q", "--orphan", "fresh"]);
    assert!(unborn(&r.0));
    r.git(&["checkout", "-q", "main"]);
    r.git(&["checkout", "-q", "--detach"]);
    assert!(!unborn(&r.0));
    r.git(&["checkout", "-q", "main"]);
    std::fs::remove_file(r.0.join(".git/objects").join(&id[..2]).join(&id[2..])).unwrap();
    assert!(!unborn(&r.0), "a broken branch is not a new one");
    let nowhere = std::env::temp_dir().join(format!("tidemark-git-none-{}", std::process::id()));
    assert!(!unborn(&nowhere));
}
