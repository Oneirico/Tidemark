//! #175: a hook judges the tree the agent is in. Real worktrees, made by git.
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

use super::*;

struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn git(dir: &Path, args: &[&str]) {
    let who = ["-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false"];
    let out = Command::new("git").args(who).args(args).current_dir(dir).output().unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
}

/// `main/`, a repository with a worktree inside it and one beside it (`feat`,
/// `out`), and `other/`, another repository. Each has a `pkg/src`.
fn trees() -> Dir {
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::SeqCst);
    let d = Dir(std::env::temp_dir().join(format!("tidemark-hook-root-{}-{n}", std::process::id())));
    let _ = std::fs::remove_dir_all(&d.0);
    for repo in ["main", "other"] {
        let at = d.0.join(repo);
        for file in [".tidemark/config.json", ".tidemark/baseline.json", "pkg/.tidemark/config.json", "pkg/src/a.ts"] {
            std::fs::create_dir_all(at.join(file).parent().unwrap()).unwrap();
            std::fs::write(at.join(file), "{}\n").unwrap();
        }
        git(&at, &["init", "-q"]);
        git(&at, &["add", "-A"]);
        git(&at, &["commit", "-q", "-m", "a"]);
    }
    git(&d.0.join("main"), &["worktree", "add", "-q", ".claude/worktrees/feat", "-b", "feat"]);
    git(&d.0.join("main"), &["worktree", "add", "-q", "../out", "-b", "out"]);
    d
}

/// Where the hook looks, from the root of `trees`.
fn chosen(d: &Dir, project: Option<&str>, cwd: &str, file: Option<&str>) -> String {
    let text = |rel: &str| d.0.join(rel).display().to_string();
    let input = Input { cwd: Some(text(cwd)), file: file.map(text), ..Input::default() };
    let root = choose(project.map(|p| d.0.join(p)), &input, Path::new("/elsewhere"));
    root.strip_prefix(&d.0).unwrap().display().to_string().replace('\\', "/")
}

const FEAT: &str = "main/.claude/worktrees/feat";

#[test]
fn a_worktree_the_agent_entered_is_judged_and_not_where_the_session_began() {
    let d = trees();
    let main = Some("main");
    for tree in [FEAT, "out"] {
        assert_eq!(chosen(&d, main, tree, None), tree, "a stop has only the folder");
        assert_eq!(chosen(&d, main, &format!("{tree}/pkg/src"), None), tree);
        // The edited file says it, wherever the agent stands; so does a new one in a new folder.
        assert_eq!(chosen(&d, main, "main", Some(&format!("{tree}/pkg/src/a.ts"))), tree);
        assert_eq!(chosen(&d, main, "main", Some(&format!("{tree}/new/deep/b.ts"))), tree);
        // A session begun in a folder of the repository is judged there still.
        assert_eq!(chosen(&d, Some("main/pkg"), tree, None), format!("{tree}/pkg"));
        // And back: begun in a worktree, now in the first checkout.
        assert_eq!(chosen(&d, Some(tree), "main", None), "main");
    }
}

#[test]
fn elsewhere_the_projects_directory_stands() {
    let d = trees();
    let main = Some("main");
    std::fs::create_dir_all(d.0.join("plain")).unwrap();
    assert_eq!(chosen(&d, main, "main/pkg/src", None), "main");
    assert_eq!(chosen(&d, main, "main", Some("main/pkg/src/a.ts")), "main");
    assert_eq!(chosen(&d, main, "plain", None), "main", "no repository");
    assert_eq!(chosen(&d, main, "other", Some("other/pkg/src/a.ts")), "main", "another repository");
    // In a worktree, but the edit was to the first checkout; and to a scratch file.
    assert_eq!(chosen(&d, main, FEAT, Some("main/pkg/src/a.ts")), "main");
    assert_eq!(chosen(&d, main, FEAT, Some("plain/a.ts")), FEAT);
    // A `.git` that leads nowhere.
    std::fs::create_dir_all(d.0.join("main/broken")).unwrap();
    std::fs::write(d.0.join("main/broken/.git"), "gitdir: /nowhere\n").unwrap();
    assert_eq!(chosen(&d, main, "main/broken", None), "main");
    assert_eq!(chosen(&d, Some("plain"), FEAT, None), "plain", "a project outside git");
}

#[test]
fn with_no_variable_a_packages_settings_are_not_the_root() {
    let d = trees();
    for tree in ["main", FEAT, "out"] {
        assert_eq!(chosen(&d, None, &format!("{tree}/pkg/src"), None), tree);
    }
    // Before there is a baseline, the outermost settings are the root's.
    std::fs::remove_file(d.0.join("other/.tidemark/baseline.json")).unwrap();
    assert_eq!(chosen(&d, None, "other/pkg/src", None), "other");
    // A folder with a baseline of its own is a root of its own.
    std::fs::write(d.0.join("other/pkg/.tidemark/baseline.json"), "{}").unwrap();
    assert_eq!(chosen(&d, None, "other/pkg/src", None), "other/pkg");
    // Settings above the repository are not its own.
    std::fs::create_dir_all(d.0.join(".tidemark")).unwrap();
    assert_eq!(chosen(&d, None, "other", None), "other");
}

#[test]
fn outside_a_repository_the_root_is_the_nearest_tidemark_or_where_it_ran() {
    let d = trees();
    for dir in ["plain/.tidemark", "plain/sub/.tidemark", "plain/sub/deep", "bare"] {
        std::fs::create_dir_all(d.0.join(dir)).unwrap();
    }
    assert_eq!(chosen(&d, None, "plain/sub/deep", None), "plain/sub");
    assert_eq!(chosen(&d, None, "bare", None), "bare");
    assert_eq!(choose(None, &Input::default(), Path::new("/elsewhere")), PathBuf::from("/elsewhere"));
}
