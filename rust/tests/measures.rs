//! Findings that share a key are held to their own measures (#180): the binary
//! end to end, on a file with two methods of one name and on one whose
//! functions have none.
//!
//! Each test returns a `Result`: a step that cannot be taken fails the test
//! with its error, without `unwrap`.
use std::error::Error;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

const GIT_ENV: &[(&str, &str)] = &[
    ("GIT_AUTHOR_NAME", "t"),
    ("GIT_AUTHOR_EMAIL", "t@example.test"),
    ("GIT_COMMITTER_NAME", "t"),
    ("GIT_COMMITTER_EMAIL", "t@example.test"),
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_CONFIG_NOSYSTEM", "1"),
];

const MARK: &str = ".tidemark/baseline.json";
const KEY: &str = "complexity|cyclomatic|src/jobs.py|run";

type Res<T> = Result<T, Box<dyn Error>>;

struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Repo {
    /// Two methods named `run`, of the given complexities, recorded and committed.
    fn jobs(first: usize, second: usize) -> Res<Repo> {
        Repo::with("src/jobs.py", &jobs(&[("First", first), ("Second", second)]))
    }

    fn with(rel: &str, body: &str) -> Res<Repo> {
        static N: AtomicU32 = AtomicU32::new(0);
        let unique = format!("tidemark-measures-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed));
        let dir = std::env::temp_dir().join(unique);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir)?;
        let r = Repo(dir);
        r.write(rel, body)?.git(&["init", "-q", "-b", "main"])?;
        r.says(&["baseline", "--measures"], 0)?;
        r.commit()?;
        Ok(r)
    }

    fn write(&self, rel: &str, body: &str) -> Res<&Repo> {
        let path = self.0.join(rel);
        std::fs::create_dir_all(path.parent().ok_or("no folder")?)?;
        std::fs::write(path, body)?;
        Ok(self)
    }

    fn git(&self, args: &[&str]) -> Res<String> {
        let out = Command::new("git").args(args).current_dir(&self.0).envs(GIT_ENV.iter().copied()).output()?;
        assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
        Ok(String::from_utf8(out.stdout)?.trim().to_owned())
    }

    fn commit(&self) -> Res<String> {
        self.git(&["add", "-A"])?;
        self.git(&["commit", "-q", "--allow-empty", "-m", "c"])?;
        self.git(&["rev-parse", "HEAD"])
    }

    /// Runs with `args`, where the exit code is `code`; what it said.
    fn says(&self, args: &[&str], code: i32) -> Res<String> {
        let out = Command::new(env!("CARGO_BIN_EXE_tidemark"))
            .args(args)
            .current_dir(&self.0)
            .envs(GIT_ENV.iter().copied())
            .env_remove("TIDEMARK_BASE")
            .env_remove("CLAUDE_PROJECT_DIR")
            .output()?;
        let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert_eq!(out.status.code(), Some(code), "{args:?}: {text}");
        Ok(text)
    }

    /// The recorded entry's line, from its `{`.
    fn entry(&self, key: &str) -> Res<String> {
        let text = std::fs::read_to_string(self.0.join(MARK))?;
        let head = format!("\"{key}\": ");
        let line = text.lines().find_map(|l| l.trim().strip_prefix(&head)).ok_or(format!("no {key}: {text}"))?;
        Ok(line.trim_end_matches(',').to_owned())
    }

    /// The mark as an older Tidemark wrote it: no entry lists its measures.
    fn age(&self) -> Res<&Repo> {
        let text = std::fs::read_to_string(self.0.join(MARK))?;
        let old = |l: &str| l.split_once(", \"ms\": [").map(|(head, tail)| (head.to_owned(), tail.ends_with(',')));
        let lines = text.lines().map(|l| match old(l) {
            Some((head, comma)) => format!("{head}}}{}\n", if comma { "," } else { "" }),
            None => format!("{l}\n"),
        });
        self.write(MARK, &lines.collect::<String>())
    }
}

/// A class per entry, each with a method `run` of that cyclomatic complexity.
/// Its lines differ from the other's, so neither is a copy.
fn jobs(classes: &[(&str, usize)]) -> String {
    let class = |(name, complexity): &(&str, usize)| {
        let low = name.to_lowercase();
        let ifs: String =
            (1..*complexity).map(|i| format!("        if {low}{i}:\n            self.{low}{i}()\n")).collect();
        format!("class {name}:\n    def run(self):\n{ifs}\n")
    };
    classes.iter().map(class).collect()
}

/// Functions without a name, each of that many lines.
fn callbacks(lines: &[usize]) -> String {
    let one = |(i, n): (usize, &usize)| {
        let body: String = (0..n - 2).map(|l| format!("  step{i}(value.part{l});\n")).collect();
        format!("on{i}((value) => {{\n{body}}});\n")
    };
    lines.iter().enumerate().map(one).collect()
}

/// The new findings of `check --format json`: each rule and message.
fn news(out: &str) -> Res<Vec<(String, String)>> {
    let v: serde_json::Value = serde_json::from_str(out.trim())?;
    let all = v.get("findings").and_then(|f| f.as_array()).ok_or("no findings")?;
    let text = |f: &serde_json::Value, k: &str| f.get(k).and_then(|v| v.as_str()).unwrap_or_default().to_owned();
    Ok(all.iter().filter(|f| text(f, "baseline") == "new").map(|f| (text(f, "rule"), text(f, "message"))).collect())
}

// The issue's example.
#[test]
fn a_method_that_grows_under_a_larger_one_of_its_name_fails_until_it_shrinks() -> Res<()> {
    let r = Repo::jobs(41, 17)?;
    assert_eq!(r.entry(KEY)?, r#"{"n": 2, "m": 41, "ms": [41, 17]}"#);
    r.says(&["check"], 0)?;

    r.write("src/jobs.py", &jobs(&[("First", 41), ("Second", 39)]))?;
    let new = news(&r.says(&["check", "--format", "json"], 1)?)?;
    let cyclomatic: Vec<_> = new.iter().filter(|(rule, _)| rule == "cyclomatic").collect();
    assert_eq!(cyclomatic.len(), 1, "{new:?}");
    assert!(cyclomatic.iter().all(|(_, m)| m.contains("run") && m.contains("39")), "{new:?}");

    // Rewriting the mark does not take the growth in.
    r.says(&["baseline"], 0)?;
    assert_eq!(r.entry(KEY)?, r#"{"n": 2, "m": 41, "ms": [41, 17]}"#);
    r.says(&["check"], 1)?;

    r.write("src/jobs.py", &jobs(&[("First", 41), ("Second", 17)]))?;
    r.says(&["check"], 0)?;
    Ok(())
}

#[test]
fn reordering_moving_shrinking_and_deleting_a_method_pass() -> Res<()> {
    let r = Repo::jobs(41, 17)?;
    for now in [
        jobs(&[("Second", 17), ("First", 41)]),
        format!("import os\n\n\n{}", jobs(&[("First", 41), ("Second", 17)])),
        jobs(&[("First", 30), ("Second", 17)]),
        jobs(&[("First", 41), ("Second", 3)]),
        jobs(&[("Second", 17)]),
        jobs(&[("First", 41)]),
    ] {
        r.write("src/jobs.py", &now)?.says(&["check"], 0)?;
    }
    Ok(())
}

#[test]
fn functions_without_a_name_are_each_held_to_their_own_length() -> Res<()> {
    const ANONYMOUS: &str = "size|function|src/app.js|<anonymous>";
    let r = Repo::with("src/app.js", &callbacks(&[300, 107, 90]))?;
    assert_eq!(r.entry(ANONYMOUS)?, r#"{"n": 3, "m": 300, "ms": [300, 107, 90]}"#);
    for same in [[90, 300, 107], [300, 90, 90], [200, 107, 10]] {
        r.write("src/app.js", &callbacks(&same))?.says(&["check"], 0)?;
    }
    r.write("src/app.js", &callbacks(&[300, 107, 250]))?;
    let new = news(&r.says(&["check", "--format", "json"], 1)?)?;
    let sizes: Vec<&String> = new.iter().filter(|(rule, _)| rule == "function").map(|(_, m)| m).collect();
    assert!(sizes.len() == 1 && sizes.iter().all(|m| m.contains("250")), "{new:?}");
    Ok(())
}

#[test]
fn check_against_a_commit_holds_each_method_to_its_measure_there() -> Res<()> {
    let r = Repo::jobs(41, 17)?;
    let base = r.git(&["rev-parse", "HEAD"])?;
    r.write("src/jobs.py", &jobs(&[("Second", 17), ("First", 41)]))?.says(&["check", "--base", &base], 0)?;
    r.write("src/jobs.py", &jobs(&[("First", 41), ("Second", 39)]))?;
    r.says(&["check", "--base", &base], 1)?;
    r.says(&["check", "--changed"], 1)?;
    Ok(())
}

#[test]
fn strict_mode_wants_a_smaller_measure_lowered_and_says_which() -> Res<()> {
    let r = Repo::jobs(41, 25)?;
    r.says(&["check", "--strict"], 0)?;
    r.write("src/jobs.py", &jobs(&[("First", 41), ("Second", 18)]))?;
    let out = r.says(&["check", "--strict"], 1)?;
    assert!(out.contains(&format!("{KEY} (25 -> 18)")), "{out}");
    r.says(&["baseline"], 0)?;
    assert_eq!(r.entry(KEY)?, r#"{"n": 2, "m": 41, "ms": [41, 18]}"#);
    r.says(&["check", "--strict"], 0)?;
    Ok(())
}

// v0.10.0 refuses a file that lists measures, so a rewrite that nobody asked to
// switch the file must leave it readable to a CI whose pin has not moved (#227).
#[test]
fn a_mark_of_an_older_tidemark_keeps_its_format_until_it_is_switched() -> Res<()> {
    const OLD: &str = r#"{"n": 2, "m": 41}"#;
    let r = Repo::jobs(41, 17)?;
    r.age()?;
    r.says(&["check", "--strict"], 0)?;
    for rewrite in [&["baseline"][..], &["baseline", "--accept-new"], &["init", "--force"]] {
        r.says(rewrite, 0)?;
        assert_eq!(r.entry(KEY)?, OLD, "{rewrite:?}");
        r.says(&["check", "--strict"], 0)?;
    }
    let out = r.says(&["baseline"], 0)?;
    assert!(out.contains("tidemark baseline --measures") && out.contains("1 entry holds"), "{out}");

    // Growth under the largest passes until the file is switched, and stays switched.
    r.write("src/jobs.py", &jobs(&[("First", 41), ("Second", 39)]))?.says(&["check"], 0)?;
    r.write("src/jobs.py", &jobs(&[("First", 41), ("Second", 17)]))?;
    let out = r.says(&["baseline", "--measures"], 0)?;
    assert!(!out.contains("--measures"), "{out}");
    r.says(&["baseline"], 0)?;
    assert_eq!(r.entry(KEY)?, r#"{"n": 2, "m": 41, "ms": [41, 17]}"#);
    r.write("src/jobs.py", &jobs(&[("First", 41), ("Second", 39)]))?.says(&["check"], 1)?;
    Ok(())
}

#[test]
fn a_new_mark_is_one_an_older_tidemark_reads() -> Res<()> {
    let r = Repo::jobs(41, 17)?;
    std::fs::remove_file(r.0.join(MARK))?;
    r.says(&["baseline"], 0)?;
    assert_eq!(r.entry(KEY)?, r#"{"n": 2, "m": 41}"#);
    Ok(())
}

#[test]
fn a_field_of_a_newer_tidemark_says_what_to_do() -> Res<()> {
    let r = Repo::jobs(41, 17)?;
    let text = std::fs::read_to_string(r.0.join(MARK))?;
    r.write(MARK, &text.replace("\"ms\"", "\"later\""))?;
    let out = r.says(&["check"], 2)?;
    assert!(out.contains("unknown field `later`") && out.contains("Moving to a new version"), "{out}");
    Ok(())
}

#[test]
fn accept_new_records_the_growth() -> Res<()> {
    let r = Repo::jobs(41, 17)?;
    r.write("src/jobs.py", &jobs(&[("First", 41), ("Second", 39)]))?.says(&["baseline", "--accept-new"], 0)?;
    assert_eq!(r.entry(KEY)?, r#"{"n": 2, "m": 41, "ms": [41, 39]}"#);
    r.says(&["check"], 0)?;
    Ok(())
}

#[test]
fn a_renamed_file_keeps_each_measure_and_what_grew_on_the_way_is_new() -> Res<()> {
    let r = Repo::jobs(41, 17)?;
    r.git(&["mv", "src/jobs.py", "src/work.py"])?;
    r.write("src/work.py", &jobs(&[("First", 41), ("Second", 20)]))?.says(&["check"], 1)?;
    r.says(&["baseline"], 0)?;
    let moved = KEY.replace("jobs", "work");
    assert_eq!(r.entry(&moved)?, r#"{"n": 2, "m": 41, "ms": [41, 17]}"#);
    r.says(&["check"], 1)?;
    r.write("src/work.py", &jobs(&[("First", 41), ("Second", 17)]))?.says(&["check", "--strict"], 0)?;
    Ok(())
}

// Neither side was switched, so what the driver writes is not either.
#[test]
fn merging_two_marks_of_an_older_tidemark_lists_no_measures() -> Res<()> {
    let r = Repo::jobs(41, 25)?;
    r.age()?;
    let mark = std::fs::read_to_string(r.0.join(MARK))?;
    for side in ["o", "a", "b"] {
        r.write(side, &mark.replace("\"m\": 41", if side == "b" { "\"m\": 33" } else { "\"m\": 41" }))?;
    }
    r.says(&["merge-baseline", "o", "a", "b"], 0)?;
    let merged = std::fs::read_to_string(r.0.join("a"))?;
    assert!(merged.contains(r#"run": {"n": 2, "m": 33}"#) && !merged.contains("\"ms\""), "{merged}");
    Ok(())
}

// One branch shrinks each method; the merged mark holds both to their new size.
#[test]
fn two_branches_that_each_shrink_one_method_merge_to_the_smaller_of_each() -> Res<()> {
    let r = Repo::jobs(41, 25)?;
    r.write(".gitattributes", &format!("{MARK} merge=tidemark\n"))?;
    // git runs the driver through sh, which would eat a Windows path's backslashes.
    let bin = env!("CARGO_BIN_EXE_tidemark").replace('\\', "/");
    r.git(&["config", "merge.tidemark.driver", &format!("'{bin}' merge-baseline %O %A %B")])?;
    r.commit()?;
    r.git(&["checkout", "-qb", "second"])?;
    r.write("src/jobs.py", &jobs(&[("First", 41), ("Second", 18)]))?.says(&["baseline"], 0)?;
    r.commit()?;
    r.git(&["checkout", "-q", "main"])?;
    r.write("src/jobs.py", &jobs(&[("First", 33), ("Second", 25)]))?.says(&["baseline"], 0)?;
    r.commit()?;
    r.git(&["merge", "-q", "--no-edit", "second"])?;
    assert_eq!(r.entry(KEY)?, r#"{"n": 2, "m": 33, "ms": [33, 18]}"#);
    r.says(&["check", "--strict"], 0)?;
    Ok(())
}
