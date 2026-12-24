//! Change coupling end to end (#147): `report --since` on throwaway
//! repositories, each rule with a planted case and its nearest neighbour.
//!
//! Each test returns a `Result`: a step that cannot be taken fails the test
//! with its error, without `unwrap`.
use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

use serde_json::{Value, json};

type Outcome = Result<(), Box<dyn Error>>;

const GIT_ENV: &[(&str, &str)] = &[
    ("GIT_AUTHOR_NAME", "t"),
    ("GIT_AUTHOR_EMAIL", "t@example.test"),
    ("GIT_COMMITTER_NAME", "t"),
    ("GIT_COMMITTER_EMAIL", "t@example.test"),
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_CONFIG_NOSYSTEM", "1"),
];

struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run(program: &str, root: &Path, args: &[&str]) -> Result<(i32, String), Box<dyn Error>> {
    let out = Command::new(program).args(args).current_dir(root).envs(GIT_ENV.iter().copied()).output()?;
    if out.status.code() == Some(2) || (program == "git" && !out.status.success()) {
        return Err(format!("{program} {args:?}: {}", String::from_utf8_lossy(&out.stderr)).into());
    }
    Ok((out.status.code().unwrap_or(-1), String::from_utf8(out.stdout)?))
}

fn tidemark(root: &Path, args: &[&str]) -> Result<(i32, String), Box<dyn Error>> {
    run(env!("CARGO_BIN_EXE_tidemark"), root, args)
}

fn repo(name: &str) -> Result<Repo, Box<dyn Error>> {
    static N: AtomicU32 = AtomicU32::new(0);
    let unique = format!("tidemark-coupling-{name}-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed));
    let r = Repo(std::env::temp_dir().join(unique));
    let _ = std::fs::remove_dir_all(&r.0);
    std::fs::create_dir_all(&r.0)?;
    run("git", &r.0, &["init", "-q", "-b", "main"])?;
    Ok(r)
}

impl Repo {
    /// `times` commits, each of which edits every one of `files`: a line of
    /// its own after what the file starts with.
    fn change(&self, times: usize, files: &[(&str, &str)]) -> Outcome {
        static N: AtomicU32 = AtomicU32::new(0);
        for _ in 0..times {
            let n = N.fetch_add(1, Ordering::Relaxed);
            for (rel, start) in files {
                let path = self.0.join(rel);
                std::fs::create_dir_all(path.parent().ok_or("no folder")?)?;
                let blank = "\n".repeat(usize::try_from(n % 97)? + 1);
                std::fs::write(path, format!("{start}\n{blank}{n}\n"))?;
            }
            run("git", &self.0, &["add", "-A"])?;
            run("git", &self.0, &["commit", "-q", "-m", "c"])?;
        }
        Ok(())
    }

    fn coupling(&self) -> Result<Value, Box<dyn Error>> {
        let (code, out) = tidemark(&self.0, &["report", "--since", "30d", "--format", "json"])?;
        assert_eq!(code, 0);
        let mut card: Value = serde_json::from_str(&out)?;
        Ok(card.pointer_mut("/changeCoupling").map(Value::take).unwrap_or_default())
    }
}

/// What `path` (`/pairs/0/commits`) holds; null where there is nothing.
fn at(v: &Value, path: &str) -> Value {
    v.pointer(path).cloned().unwrap_or_default()
}

/// Each pair as `a + b: link`.
fn pairs(coupling: &Value) -> Vec<String> {
    let row = |p: &Value| {
        let text = |path: &str| at(p, path).as_str().unwrap_or_default().to_owned();
        format!("{} + {}: {}", text("/files/0/file"), text("/files/1/file"), text("/link"))
    };
    at(coupling, "/pairs").as_array().into_iter().flatten().map(row).collect()
}

#[test]
fn two_files_kept_in_step_by_hand_are_reported_and_an_imported_one_says_so() -> Outcome {
    let r = repo("hidden")?;
    r.change(4, &[("api/rule.ts", "import './db';"), ("worker/rule.py", "x = 1"), ("api/db.ts", "")])?;
    r.change(1, &[("api/rule.ts", "import './db';")])?;
    let c = r.coupling()?;
    let want =
        ["api/db.ts + worker/rule.py: none", "api/db.ts + api/rule.ts: import", "api/rule.ts + worker/rule.py: none"];
    assert_eq!(pairs(&c), want);
    let first = json!({ "commits": 4, "link": "none", "files": [
        { "file": "api/db.ts", "commits": 4, "share": 1.0 }, { "file": "worker/rule.py", "commits": 4, "share": 1.0 }] });
    assert_eq!(at(&c, "/pairs/0"), first);
    assert_eq!(at(&c, "/pairs/1/files/1"), json!({ "file": "api/rule.ts", "commits": 5, "share": 0.8 }));
    assert_eq!([at(&c, "/commits"), at(&c, "/sweeps")], [json!(5), json!(0)]);
    assert_eq!([at(&c, "/maxFiles"), at(&c, "/minCommits"), at(&c, "/minShare")], [json!(50), json!(4), json!(0.5)]);
    for format in ["text", "markdown"] {
        let (_, out) = tidemark(&r.0, &["report", "--since", "30d", "--format", format])?;
        assert!(out.contains("files that change together in 30d"), "{out}");
        assert!(out.contains("worker/rule.py") && out.contains("1 pair that an import joins"), "{out}");
    }
    Ok(())
}

#[test]
fn a_test_upkeep_and_generated_files_are_in_no_pair_and_a_data_file_is() -> Outcome {
    let r = repo("noise")?;
    let generated = "# Code generated by a tool. DO NOT EDIT.";
    r.change(
        4,
        &[
            ("src/a.ts", ""),
            ("src/a.test.ts", ""),
            ("package-lock.json", ""),
            ("package.json", ""),
            ("CHANGELOG.md", ""),
            ("src/client.py", generated),
            ("conf/client.yaml", generated),
            ("conf/limits.yaml", "a: 1"),
        ],
    )?;
    assert_eq!(pairs(&r.coupling()?), ["conf/limits.yaml + src/a.ts: unknown"]);
    Ok(())
}

#[test]
fn a_moved_file_starts_at_its_new_path_and_the_move_is_no_change() -> Outcome {
    let r = repo("moved")?;
    r.change(3, &[("old/a.ts", ""), ("old/b.ts", "")])?;
    std::fs::rename(r.0.join("old"), r.0.join("new"))?;
    run("git", &r.0, &["add", "-A"])?;
    run("git", &r.0, &["commit", "-q", "-m", "move"])?;
    r.change(3, &[("new/a.ts", ""), ("new/b.ts", "")])?;
    assert!(pairs(&r.coupling()?).is_empty(), "three commits, not four with the move, nor seven");
    r.change(1, &[("new/a.ts", ""), ("new/b.ts", "")])?;
    let c = r.coupling()?;
    assert_eq!(pairs(&c), ["new/a.ts + new/b.ts: none"]);
    assert_eq!(at(&c, "/pairs/0/commits"), json!(4));
    Ok(())
}

#[test]
fn a_shallow_clone_is_not_counted_and_says_so() -> Outcome {
    let r = repo("deep")?;
    r.change(6, &[("a.ts", ""), ("b.ts", "")])?;
    let url = format!("file://{}", r.0.display());
    let cut = repo("cut")?;
    run("git", &cut.0, &["clone", "-q", "--depth", "5", &url, "c"])?;
    let (code, out) = tidemark(&cut.0.join("c"), &["report", "--since", "30d"])?;
    assert_eq!(code, 0);
    assert!(
        out.contains("files that change together in 30d") && out.contains("not counted — a shallow clone"),
        "{out}"
    );
    assert_eq!(pairs(&r.coupling()?), ["a.ts + b.ts: none"], "the whole clone is counted");
    Ok(())
}

#[test]
fn the_gate_the_baseline_and_a_report_without_a_window_know_nothing_of_it() -> Outcome {
    let r = repo("gate")?;
    r.change(5, &[("a.ts", ""), ("b.ts", "")])?;
    let (code, out) = tidemark(&r.0, &["check"])?;
    assert!(code == 0 && !out.contains("change together"), "{out}");
    let (_, out) = tidemark(&r.0, &["report", "--format", "json"])?;
    assert!(!out.contains("changeCoupling"));
    let (_, out) = tidemark(&r.0, &["report", "--changed", "--since", "30d", "--format", "json"])?;
    assert!(out.contains("hotspotsWindow") && !out.contains("changeCoupling"), "{out}");
    tidemark(&r.0, &["baseline", "--accept-new"])?;
    assert!(!std::fs::read_to_string(r.0.join(".tidemark/baseline.json"))?.contains("coupling"));
    Ok(())
}
