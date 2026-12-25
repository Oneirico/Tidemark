//! A renamed file keeps its recorded debt, and nothing else does (#176): the
//! binary end to end, on throwaway git repositories.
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

type Res<T> = Result<T, Box<dyn Error>>;

struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Repo {
    fn empty() -> Res<Repo> {
        static N: AtomicU32 = AtomicU32::new(0);
        let unique = format!("tidemark-renames-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed));
        let dir = std::env::temp_dir().join(unique);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir)?;
        Ok(Repo(dir))
    }

    /// `files` with their debt recorded, committed.
    fn with(files: &[(&str, &str)]) -> Res<Repo> {
        let r = Repo::empty()?;
        r.write(files)?.git(&["init", "-q", "-b", "main"])?;
        assert_eq!(r.run(&["baseline"])?.0, 0);
        r.commit()?;
        Ok(r)
    }

    fn write(&self, files: &[(&str, &str)]) -> Res<&Repo> {
        for (rel, body) in files {
            let path = self.0.join(rel);
            std::fs::create_dir_all(path.parent().ok_or("no folder")?)?;
            std::fs::write(path, body)?;
        }
        Ok(self)
    }

    fn git(&self, args: &[&str]) -> Res<String> {
        let out = Command::new("git").args(args).current_dir(&self.0).envs(GIT_ENV.iter().copied()).output()?;
        assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
        Ok(String::from_utf8(out.stdout)?.trim().to_owned())
    }

    fn mv(&self, from: &str, to: &str) -> Res<&Repo> {
        std::fs::create_dir_all(self.0.join(to).parent().ok_or("no folder")?)?;
        self.git(&["mv", from, to])?;
        Ok(self)
    }

    fn commit(&self) -> Res<String> {
        self.git(&["add", "-A"])?;
        self.git(&["commit", "-q", "--allow-empty", "-m", "c"])?;
        self.git(&["rev-parse", "HEAD"])
    }

    /// Exit code, stdout and stderr together.
    fn run(&self, args: &[&str]) -> Res<(i32, String)> {
        let out = Command::new(env!("CARGO_BIN_EXE_tidemark"))
            .args(args)
            .current_dir(&self.0)
            .envs(GIT_ENV.iter().copied())
            .env_remove("TIDEMARK_BASE")
            .env_remove("CLAUDE_PROJECT_DIR")
            .output()?;
        let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        Ok((out.status.code().unwrap_or(-1), text))
    }

    /// `run`, where the exit code is `code`; what it said.
    fn says(&self, args: &[&str], code: i32) -> Res<String> {
        let (got, text) = self.run(args)?;
        assert_eq!(got, code, "{args:?}: {text}");
        Ok(text)
    }

    fn mark(&self) -> Res<serde_json::Value> {
        Ok(serde_json::from_str(&std::fs::read_to_string(self.0.join(MARK))?)?)
    }

    /// How many `any` the mark holds for `file`.
    fn any(&self, file: &str) -> Res<u64> {
        Ok(at(&self.mark()?, &["entries", &any_in(file), "n"]).as_u64().unwrap_or(0))
    }

    /// No rename seen: `check` fails as it did, and `baseline` drops the entry.
    fn is_no_rename(&self) -> Res<()> {
        let out = self.says(&["check"], 1)?;
        assert!(!out.contains("Renamed"), "{out}");
        let out = self.says(&["baseline"], 0)?;
        assert!(!out.contains("renamed") && out.contains("NOT recorded"), "{out}");
        self.says(&["check"], 1)?;
        Ok(())
    }
}

/// The value at `path`; null where there is none.
fn at(v: &serde_json::Value, path: &[&str]) -> serde_json::Value {
    path.iter().try_fold(v, |v, k| v.get(k)).cloned().unwrap_or_default()
}

fn any_in(file: &str) -> String {
    format!("escape-hatches|any|{file}|any")
}

/// A module with 30 lines of its own and `n` of `any`.
fn debt(name: &str, n: usize) -> String {
    let own: String = (0..30).map(|i| format!("export const {name}{i} = {i} + {name}Offset;\n")).collect();
    own + &anys(name, n)
}

fn anys(name: &str, n: usize) -> String {
    (0..n).map(|i| format!("export const {name}Loose{i} = {name}{i} as any;\n")).collect()
}

const PENDING: &str = "Renamed, and the baseline still holds the debt under the old path:";

#[test]
fn a_pure_rename_fails_check_names_itself_and_one_baseline_moves_the_mark() -> Res<()> {
    let r = Repo::with(&[("src/old.ts", &debt("a", 3))])?;
    r.mv("src/old.ts", "src/new.ts")?;
    let out = r.says(&["check"], 1)?;
    assert!(out.contains(PENDING) && out.contains("    src/old.ts -> src/new.ts\n"), "{out}");
    assert!(out.contains("The 3 new findings are that debt: run `tidemark baseline`"), "{out}");
    let out = r.says(&["baseline"], 0)?;
    assert!(out.contains("renamed src/old.ts -> src/new.ts: its mark moved with it (1 entry)"), "{out}");
    assert_eq!((r.any("src/old.ts")?, r.any("src/new.ts")?), (0, 3));
    r.says(&["check", "--strict"], 0)?;
    // Nothing is left to move: a second run says and changes nothing.
    let mark = r.mark()?;
    assert!(!r.says(&["baseline"], 0)?.contains("renamed"));
    assert_eq!(r.mark()?, mark);
    Ok(())
}

#[test]
fn new_debt_in_the_renamed_file_or_beside_it_is_new_and_not_recorded() -> Res<()> {
    let r = Repo::with(&[("src/old.ts", &debt("a", 3)), ("src/other.ts", &debt("b", 1))])?;
    r.mv("src/old.ts", "src/new.ts")?;
    r.write(&[
        ("src/new.ts", &(debt("a", 5) + "// @ts-ignore\nexport const q = 1;\n")),
        ("src/other.ts", &debt("b", 2)),
    ])?;
    // 5 `any` where 3 were, a new kind, and one more next door.
    let out = r.says(&["check"], 1)?;
    assert!(out.contains("3 of the "), "{out}");
    assert!(out.contains(" new findings are that debt, the rest new"), "{out}");
    let out = r.says(&["baseline"], 0)?;
    assert!(out.contains("src/old.ts -> src/new.ts") && out.contains("NOT recorded"), "{out}");
    assert_eq!((r.any("src/new.ts")?, r.any("src/other.ts")?), (3, 1));
    assert!(!r.mark()?.to_string().contains("ts-ignore"), "{}", r.mark()?);
    let out = r.says(&["check"], 1)?;
    assert!(!out.contains("Renamed"), "{out}");
    Ok(())
}

#[test]
fn a_measure_that_grew_with_the_rename_is_new() -> Res<()> {
    let long = |n: usize| (0..n).map(|i| format!("export const v{i} = {i};\n")).collect::<String>();
    let r = Repo::with(&[("src/old.ts", &long(500))])?;
    r.mv("src/old.ts", "src/new.ts")?.write(&[("src/new.ts", &long(510))])?;
    let out = r.says(&["check"], 1)?;
    assert!(out.contains("None of what is new is only that debt"), "{out}");
    r.says(&["baseline"], 0)?;
    assert_eq!(at(&r.mark()?, &["entries", "size|file|src/new.ts|file", "m"]), 500);
    r.says(&["check"], 1)?;
    Ok(())
}

#[test]
fn a_rename_already_committed_is_found_from_the_commit_of_the_mark() -> Res<()> {
    let r = Repo::with(&[("src/old.ts", &debt("a", 3))])?;
    r.write(&[("src/more.ts", "export const more = 1;\n")])?.commit()?;
    r.mv("src/old.ts", "src/new.ts")?.commit()?;
    r.write(&[("src/more.ts", "export const more = 2;\n")])?.commit()?;
    assert!(r.says(&["check"], 1)?.contains("src/old.ts -> src/new.ts"));
    r.says(&["baseline"], 0)?;
    r.commit()?;
    r.says(&["check", "--strict"], 0)?;
    Ok(())
}

#[test]
fn a_base_branch_s_baseline_taken_by_hand_after_the_rename_moves_too() -> Res<()> {
    let r = Repo::with(&[("src/old.ts", &debt("a", 3))])?;
    let theirs = std::fs::read_to_string(r.0.join(MARK))?;
    r.mv("src/old.ts", "src/new.ts")?.says(&["baseline"], 0)?;
    r.commit()?; // the mark's newest commit holds the rename; the one before does not
    r.write(&[(MARK, &theirs)])?;
    r.says(&["baseline"], 0)?;
    assert_eq!((r.any("src/old.ts")?, r.any("src/new.ts")?), (0, 3));
    Ok(())
}

#[test]
fn the_merge_driver_joins_a_rename_with_a_lowering_of_the_old_path() -> Res<()> {
    let r = Repo::with(&[("src/old.ts", &debt("a", 5)), (".gitattributes", &format!("{MARK} merge=tidemark\n"))])?;
    let driver = format!("'{}' merge-baseline %O %A %B", env!("CARGO_BIN_EXE_tidemark"));
    r.git(&["config", "merge.tidemark.driver", &driver])?;
    r.git(&["checkout", "-q", "-b", "renames"])?;
    r.mv("src/old.ts", "src/new.ts")?.says(&["baseline"], 0)?;
    r.commit()?;
    r.git(&["checkout", "-q", "main"])?;
    r.write(&[("src/old.ts", &debt("a", 2))])?.says(&["baseline"], 0)?;
    r.commit()?;
    r.git(&["merge", "-q", "--no-edit", "renames"])?;
    assert_eq!((r.any("src/old.ts")?, r.any("src/new.ts")?), (0, 5));
    // The merged file holds fewer: strict asks for what a merge always may.
    r.says(&["check"], 0)?;
    r.says(&["check", "--strict"], 1)?;
    r.says(&["baseline"], 0)?;
    assert_eq!(r.any("src/new.ts")?, 2);
    Ok(())
}

#[test]
fn a_copy_and_two_files_swapped_are_no_renames() -> Res<()> {
    let r = Repo::with(&[("src/old.ts", &debt("a", 3))])?;
    r.write(&[("src/new.ts", &debt("a", 3))])?.is_no_rename()?;
    assert_eq!((r.any("src/old.ts")?, r.any("src/new.ts")?), (3, 0));

    let r = Repo::with(&[("src/a.ts", &debt("a", 3)), ("src/b.ts", &debt("b", 1))])?;
    r.write(&[("src/a.ts", &debt("b", 1)), ("src/b.ts", &debt("a", 3))])?.is_no_rename()?;
    assert_eq!((r.any("src/a.ts")?, r.any("src/b.ts")?), (1, 1));
    Ok(())
}

#[test]
fn a_split_a_file_a_little_alike_and_a_small_one_edited_are_no_renames() -> Res<()> {
    let r = Repo::with(&[("src/old.ts", &(debt("a", 2) + &debt("b", 2)))])?;
    std::fs::remove_file(r.0.join("src/old.ts"))?;
    r.write(&[("src/x.ts", &debt("a", 2)), ("src/y.ts", &debt("b", 2))])?.is_no_rename()?;

    let r = Repo::with(&[("src/old.ts", &debt("a", 3))])?;
    std::fs::remove_file(r.0.join("src/old.ts"))?;
    r.write(&[("src/new.ts", &debt("b", 3))])?.is_no_rename()?;

    let small = |v: u32| format!("import x from 'x';\nexport const a = x as any;\nexport const b = {v};\n");
    let r = Repo::with(&[("src/old.ts", &small(1))])?;
    r.mv("src/old.ts", "src/new.ts")?.write(&[("src/new.ts", &small(2))])?.is_no_rename()?;
    // The same small file, unchanged, is one.
    r.write(&[("src/new.ts", &small(1))])?;
    r.git(&["checkout", "-q", "HEAD", "--", MARK])?;
    r.says(&["baseline"], 0)?;
    r.says(&["check", "--strict"], 0)?;
    Ok(())
}

#[test]
fn the_debt_of_a_deleted_file_does_not_pay_for_a_new_one() -> Res<()> {
    let r = Repo::with(&[("src/a.ts", &debt("a", 5)), ("src/b.ts", &debt("b", 1))])?;
    r.mv("src/b.ts", "src/c.ts")?;
    std::fs::remove_file(r.0.join("src/a.ts"))?;
    r.write(&[("src/c.ts", &debt("b", 4)), ("src/fresh.ts", &debt("z", 5))])?;
    r.says(&["baseline"], 0)?;
    assert_eq!((r.any("src/c.ts")?, r.any("src/fresh.ts")?, r.any("src/a.ts")?), (1, 0, 0));
    r.says(&["check"], 1)?;
    Ok(())
}

#[test]
fn a_directory_with_spaces_and_accents_in_its_paths_is_renamed_whole() -> Res<()> {
    let files = [("src/été/a b.ts", debt("a", 2)), ("src/été/ü.ts", debt("b", 3)), ("src/été/deep/c.ts", debt("c", 1))];
    let files: Vec<(&str, &str)> = files.iter().map(|(p, t)| (*p, t.as_str())).collect();
    let r = Repo::with(&files)?;
    r.mv("src/été", "src/hiver nord")?;
    let out = r.says(&["check"], 1)?;
    assert!(out.contains("src/été/a b.ts -> src/hiver nord/a b.ts"), "{out}");
    let out = r.says(&["baseline"], 0)?;
    assert_eq!(out.matches("tidemark: renamed ").count(), 3, "{out}");
    assert_eq!(
        (r.any("src/hiver nord/a b.ts")?, r.any("src/hiver nord/ü.ts")?, r.any("src/hiver nord/deep/c.ts")?),
        (2, 3, 1)
    );
    r.says(&["check", "--strict"], 0)?;
    Ok(())
}

#[test]
fn a_rename_of_case_alone_is_a_rename() -> Res<()> {
    let r = Repo::with(&[("src/Old.ts", &debt("a", 3))])?;
    r.mv("src/Old.ts", "src/old.ts")?.says(&["baseline"], 0)?;
    assert_eq!((r.any("src/Old.ts")?, r.any("src/old.ts")?), (0, 3));
    r.says(&["check", "--strict"], 0)?;
    Ok(())
}

fn cases(names: std::ops::Range<usize>) -> String {
    let one = |i| format!("test('case {i}', () => {{\n  expect(run({i})).toBe({});\n}});\n", i * 7);
    "import { run } from './run';\n".to_owned() + &names.map(one).collect::<String>()
}

#[test]
fn a_test_file_s_floor_moves_and_a_test_lost_on_the_way_is_still_missed() -> Res<()> {
    let r = Repo::with(&[("src/old.test.ts", &cases(0..20))])?;
    r.mv("src/old.test.ts", "src/new.test.ts")?;
    let out = r.says(&["check"], 1)?;
    assert!(out.contains("fell from 20 to 0") && out.contains("src/old.test.ts -> src/new.test.ts"), "{out}");
    r.write(&[("src/new.test.ts", &cases(0..18))])?;
    let out = r.says(&["baseline"], 0)?;
    assert!(out.contains("(0 entries, 1 floor)") && out.contains("NOT lowered"), "{out}");
    assert_eq!(at(&r.mark()?, &["floors"]), serde_json::json!({ "test-count|src/new.test.ts|tests": 20 }));
    assert!(r.says(&["check"], 1)?.contains("fell from 20 to 18"));
    r.write(&[("src/new.test.ts", &cases(0..20))])?.says(&["check", "--strict"], 0)?;
    Ok(())
}

#[test]
fn accept_new_moves_first_and_accepts_only_the_rest() -> Res<()> {
    let r = Repo::with(&[("src/old.ts", &debt("a", 3))])?;
    r.mv("src/old.ts", "src/new.ts")?.write(&[("src/new.ts", &debt("a", 4))])?;
    let out = r.says(&["baseline", "--accept-new"], 0)?;
    assert!(out.contains("src/old.ts -> src/new.ts"), "{out}");
    assert_eq!(r.any("src/new.ts")?, 4);
    Ok(())
}

#[test]
fn a_run_of_one_check_moves_the_marks_of_the_others_too() -> Res<()> {
    let r = Repo::with(&[("src/old.ts", &debt("a", 3))])?;
    r.mv("src/old.ts", "src/new.ts")?.says(&["baseline", "--only", "size"], 0)?;
    r.commit()?;
    r.says(&["check", "--strict"], 0)?;
    Ok(())
}

#[test]
fn outside_git_and_in_a_shallow_clone_nothing_is_said_and_nothing_fails() -> Res<()> {
    let r = Repo::empty()?;
    r.write(&[("src/old.ts", &debt("a", 3))])?.says(&["baseline"], 0)?;
    std::fs::rename(r.0.join("src/old.ts"), r.0.join("src/new.ts"))?;
    r.is_no_rename()?;

    let r = Repo::with(&[("src/old.ts", &debt("a", 3))])?;
    r.mv("src/old.ts", "src/new.ts")?.commit()?;
    let clone = Repo::empty()?;
    let from = format!("file://{}", r.0.display());
    clone.git(&["clone", "-q", "--depth", "1", &from, "."])?;
    clone.is_no_rename()?;
    // With the commit of the mark in the clone, the rename is seen.
    let deep = Repo::empty()?;
    deep.git(&["clone", "-q", "--depth", "2", &from, "."])?;
    assert!(deep.says(&["check"], 1)?.contains(PENDING));
    Ok(())
}

#[test]
fn check_against_a_commit_fails_until_the_mark_is_moved_and_then_follows_the_rename() -> Res<()> {
    let r = Repo::with(&[("src/old.ts", &debt("a", 3))])?;
    let base = r.git(&["rev-parse", "HEAD"])?;
    r.mv("src/old.ts", "src/new.ts")?.commit()?;
    for args in [&["check", "--base", &base][..], &["check", "--changed", "--base", &base]] {
        let out = r.says(args, 1)?;
        assert!(out.contains(PENDING) && out.contains("The 3 new findings are that debt"), "{out}");
    }
    r.says(&["baseline"], 0)?;
    for args in [&["check", "--base", &base][..], &["check", "--changed", "--base", &base]] {
        r.says(args, 0)?;
    }
    assert!(r.says(&["report", "--base", &base], 0)?.contains("1 file renamed since then"));
    // What the renamed file adds since the commit is new against it.
    r.write(&[("src/new.ts", &debt("a", 4))])?;
    for args in [&["check", "--base", &base][..], &["check", "--changed", "--base", &base]] {
        let out = r.says(args, 1)?;
        assert!(out.contains("FAIL: 1 new finding") || out.contains("tidemark: 1 to fix in 1 changed file"), "{out}");
    }
    Ok(())
}

#[test]
fn an_edit_hook_names_the_rename_and_passes_once_the_mark_is_moved() -> Res<()> {
    let r = Repo::with(&[("src/old.ts", &debt("a", 3))])?;
    r.mv("src/old.ts", "src/new.ts")?;
    let out = r.says(&["check", "--changed"], 1)?;
    assert!(out.contains("src/old.ts -> src/new.ts") && out.contains("run `tidemark baseline`"), "{out}");
    let out = r.says(&["hook", "edit"], 2)?;
    assert!(out.contains("run `tidemark baseline`"), "{out}");
    r.says(&["baseline"], 0)?;
    r.says(&["check", "--changed"], 0)?;
    r.says(&["hook", "stop"], 0)?;
    Ok(())
}

/// Two copies of one function, a loop of two modules and a forbidden import.
fn crossing(r: &Repo) -> Res<()> {
    let body: String = (0..24).map(|i| format!("  total += weigh(input[{i}], total) * {i};\n")).collect();
    let copy = |name: &str| format!("export function {name}(input) {{\n  let total = 0;\n{body}  return total;\n}}\n");
    r.write(&[
        ("src/ui/one.js", &format!("import {{ load }} from '../db/load.js';\n{}export const u = load;\n", copy("sum"))),
        ("src/two.js", &copy("add")),
        ("src/loop/a.js", "import { b } from './b.js';\nexport const a = () => b;\n"),
        ("src/loop/b.js", "import { a } from './a.js';\nexport const b = () => a;\n"),
        ("src/db/load.js", "export const load = 1;\n"),
        (
            ".tidemark/config.json",
            r#"{"checks":{"layers":{"rules":[{"name":"ui","files":["src/**"],"except":["src/db/**"],"forbid":["(^|/)db/"]}]}}}"#,
        ),
    ])?;
    Ok(())
}

#[test]
fn findings_of_several_files_follow_a_rename_of_any_of_them() -> Res<()> {
    let r = Repo::empty()?;
    crossing(&r)?;
    r.git(&["init", "-q", "-b", "main"])?;
    r.says(&["baseline"], 0)?;
    r.commit()?;
    let keys = r.mark()?.to_string();
    for check in
        ["duplication|copied|src/ui/one.js", "cycles|cycle|src/loop/a.js", "layers|forbidden-import|src/ui/one.js"]
    {
        assert!(keys.contains(check), "{check} is not in {keys}");
    }
    // The other copy, the first of the loop, and the importer one folder down.
    r.mv("src/two.js", "src/zwei.js")?.mv("src/loop/a.js", "src/loop/c.js")?.mv("src/ui/one.js", "src/ui/x/one.js")?;
    r.write(&[("src/loop/b.js", "import { a } from './c.js';\nexport const b = () => a;\n")])?;
    let one = std::fs::read_to_string(r.0.join("src/ui/x/one.js"))?;
    r.write(&[("src/ui/x/one.js", &one.replace("../db/", "../../db/"))])?;
    let out = r.says(&["check"], 1)?;
    assert!(
        out.contains("The 3 new findings are that debt") && out.contains("src/loop/a.js -> src/loop/c.js"),
        "{out}"
    );
    r.says(&["baseline"], 0)?;
    r.says(&["check", "--strict"], 0)?;
    Ok(())
}

#[test]
fn json_and_markdown_carry_the_rename_and_sarif_stays_as_it_was() -> Res<()> {
    let r = Repo::with(&[("src/old.ts", &debt("a", 1))])?;
    let json = |out: &str| serde_json::from_str::<serde_json::Value>(out);
    assert!(json(&r.says(&["report", "--format", "json"], 0)?)?.get("renames").is_none());
    r.mv("src/old.ts", "src/new.ts")?;
    let got = json(&r.says(&["check", "--format", "json"], 1)?)?;
    let want = serde_json::json!({
        "pending": [{ "from": "src/old.ts", "to": "src/new.ts", "entries": 1, "floors": 0 }],
        "explained": 1,
        "followed": [],
    });
    assert_eq!(at(&got, &["renames"]), want);
    assert!(r.says(&["check", "--format", "markdown"], 1)?.contains("- src/old.ts -> src/new.ts"));
    let sarif = json(&r.says(&["check", "--format", "sarif"], 1)?)?;
    let state = sarif.pointer("/runs/0/results/0/baselineState").cloned().unwrap_or_default();
    assert_eq!(state, "new");
    Ok(())
}
