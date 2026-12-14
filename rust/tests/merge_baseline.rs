//! `tidemark merge-baseline` end to end (#90): a throwaway repository wired as
//! `tidemark init` says, two branches that each move the baseline, and a real
//! `git merge` running the driver.
//!
//! Each test returns a `Result`: a step that cannot be taken fails the test
//! with its error, without `unwrap`.
use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

type Outcome = Result<(), Box<dyn Error>>;

const GIT_ENV: &[(&str, &str)] = &[
    ("GIT_AUTHOR_NAME", "t"),
    ("GIT_AUTHOR_EMAIL", "t@example.test"),
    ("GIT_COMMITTER_NAME", "t"),
    ("GIT_COMMITTER_EMAIL", "t@example.test"),
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_CONFIG_NOSYSTEM", "1"),
];

const FILE: &str = ".tidemark/baseline.json";

struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch(name: &str) -> Result<Dir, Box<dyn Error>> {
    static N: AtomicU32 = AtomicU32::new(0);
    let unique = format!("tidemark-merge-{name}-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed));
    let dir = std::env::temp_dir().join(unique);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".tidemark"))?;
    Ok(Dir(dir))
}

/// Exit code, stdout and stderr together.
fn git(root: &Path, args: &[&str]) -> Result<(i32, String), Box<dyn Error>> {
    let out = Command::new("git").args(args).current_dir(root).envs(GIT_ENV.iter().copied()).output()?;
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    Ok((out.status.code().unwrap_or(-1), text))
}

fn ok(root: &Path, args: &[&str]) -> Outcome {
    let (code, text) = git(root, args)?;
    if code != 0 {
        return Err(format!("git {args:?}: {text}").into());
    }
    Ok(())
}

/// A baseline of `n` per entry, sorted, as `tidemark baseline` writes it.
fn baseline(entries: &[(&str, u32)]) -> String {
    let rows: Vec<String> = entries.iter().map(|(k, n)| format!("\"{k}\": {{\"n\": {n}}}")).collect();
    let body = if rows.is_empty() { "{}".to_owned() } else { format!("{{\n    {}\n  }}", rows.join(",\n    ")) };
    format!("{{\n  \"version\": 2,\n  \"entries\": {body}\n}}\n")
}

fn commit(root: &Path, text: &str, message: &str) -> Outcome {
    std::fs::write(root.join(FILE), text)?;
    ok(root, &["add", "-A"])?;
    ok(root, &["commit", "-qm", message])
}

/// A repository on `main` with `base`, and branches `a` and `b` from it.
fn repository(name: &str, base: &str, a: &str, b: &str) -> Result<Dir, Box<dyn Error>> {
    let dir = scratch(name)?;
    let root = dir.0.as_path();
    ok(root, &["init", "-q", "-b", "main"])?;
    std::fs::write(root.join(".gitattributes"), format!("{FILE} merge=tidemark\n"))?;
    // git runs the driver through sh, which would eat a Windows path's backslashes.
    let bin = env!("CARGO_BIN_EXE_tidemark").replace('\\', "/");
    let driver = format!("'{bin}' merge-baseline %O %A %B");
    ok(root, &["config", "merge.tidemark.driver", &driver])?;
    commit(root, base, "base")?;
    ok(root, &["checkout", "-qb", "a"])?;
    commit(root, a, "a")?;
    ok(root, &["checkout", "-q", "main"])?;
    ok(root, &["checkout", "-qb", "b"])?;
    commit(root, b, "b")?;
    Ok(dir)
}

// Neighbouring lines, so git's own line merge would have conflicted (#43).
#[test]
fn neighbouring_entries_moved_on_two_branches_merge_to_the_lower() -> Outcome {
    let base = baseline(&[("c|r|a.py|k", 3), ("c|r|b.py|k", 3)]);
    let a = baseline(&[("c|r|a.py|k", 2), ("c|r|b.py|k", 1)]);
    let b = baseline(&[("c|r|a.py|k", 1), ("c|r|b.py|k", 2)]);
    let dir = repository("lower", &base, &a, &b)?;
    let root = dir.0.as_path();
    let (code, text) = git(root, &["merge", "-q", "--no-edit", "a"])?;
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("2 entries lowered on both sides took the lower"), "{text}");
    assert_eq!(std::fs::read_to_string(root.join(FILE))?, baseline(&[("c|r|a.py|k", 1), ("c|r|b.py|k", 1)]));
    Ok(())
}

#[test]
fn an_accept_new_on_one_branch_and_a_removal_on_the_other_both_stand() -> Outcome {
    let base = baseline(&[("c|r|a.py|k", 1), ("c|r|b.py|k", 1)]);
    let a = baseline(&[("c|r|a.py|k", 1), ("c|r|b.py|k", 1), ("c|r|c.py|k", 1)]);
    let b = baseline(&[("c|r|a.py|k", 1)]);
    let dir = repository("accept", &base, &a, &b)?;
    let root = dir.0.as_path();
    let (code, text) = git(root, &["merge", "-q", "--no-edit", "a"])?;
    assert_eq!(code, 0, "{text}");
    assert_eq!(std::fs::read_to_string(root.join(FILE))?, baseline(&[("c|r|a.py|k", 1), ("c|r|c.py|k", 1)]));
    Ok(())
}

// The nearest false positive: two `--accept-new`s are two decisions; the driver takes neither.
#[test]
fn an_entry_raised_on_both_branches_to_different_values_is_left_conflicted() -> Outcome {
    let base = baseline(&[("c|r|a.py|k", 1)]);
    let a = baseline(&[("c|r|a.py|k", 2)]);
    let b = baseline(&[("c|r|a.py|k", 3)]);
    let dir = repository("raised", &base, &a, &b)?;
    let root = dir.0.as_path();
    let (code, text) = git(root, &["merge", "-q", "--no-edit", "a"])?;
    assert_ne!(code, 0, "{text}");
    assert!(text.contains("left as conflict markers"), "{text}");
    let left = std::fs::read_to_string(root.join(FILE))?;
    assert!(
        left.contains(
            "<<<<<<< ours\n    \"c|r|a.py|k\": {\"n\": 3}\n=======\n    \"c|r|a.py|k\": {\"n\": 2}\n>>>>>>> theirs\n"
        ),
        "{left}"
    );
    let (_, status) = git(root, &["status", "--porcelain"])?;
    assert!(status.contains(&format!("UU {FILE}")), "{status}");
    Ok(())
}

#[test]
fn a_baseline_it_cannot_read_is_refused_and_left_as_git_wrote_it() -> Outcome {
    let dir = scratch("refused")?;
    let root = dir.0.as_path();
    std::fs::write(root.join("o"), baseline(&[]))?;
    std::fs::write(root.join("a"), "{\"version\": 1, \"entries\": {}}")?;
    std::fs::write(root.join("b"), baseline(&[]))?;
    let out = Command::new(env!("CARGO_BIN_EXE_tidemark"))
        .args(["merge-baseline", "o", "a", "b"])
        .current_dir(root)
        .output()?;
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(std::fs::read_to_string(root.join("a"))?, "{\"version\": 1, \"entries\": {}}");
    let usage =
        Command::new(env!("CARGO_BIN_EXE_tidemark")).args(["merge-baseline", "o"]).current_dir(root).output()?;
    assert_eq!(usage.status.code(), Some(2));
    Ok(())
}

// Added on both branches: git hands the driver an empty ancestor.
#[test]
fn a_baseline_new_on_both_branches_merges_from_an_empty_ancestor() -> Outcome {
    let dir = scratch("empty")?;
    let root = dir.0.as_path();
    std::fs::write(root.join("o"), "")?;
    std::fs::write(root.join("a"), baseline(&[("c|r|a.py|k", 1)]))?;
    std::fs::write(root.join("b"), baseline(&[("c|r|b.py|k", 1)]))?;
    let out = Command::new(env!("CARGO_BIN_EXE_tidemark"))
        .args(["merge-baseline", "o", "a", "b"])
        .current_dir(root)
        .output()?;
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(std::fs::read_to_string(root.join("a"))?, baseline(&[("c|r|a.py|k", 1), ("c|r|b.py|k", 1)]));
    Ok(())
}
