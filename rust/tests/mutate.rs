//! `tidemark mutate` end to end, on throwaway repositories (#42). The tests'
//! commands are `sh`, `true`, `false` and `grep`, so the run needs no
//! language's toolchain: what is under test is the planting, the copy, the
//! process group and the ratchet, not a test runner.
//!
//! Each test returns a `Result`: a step that cannot be taken fails the test
//! with its error, without `unwrap`.
#![cfg(unix)]

use std::collections::BTreeMap;
use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

type Outcome = Result<(), Box<dyn Error>>;

struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch(name: &str) -> Result<PathBuf, Box<dyn Error>> {
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("tidemark-mutate-e2e-{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn repo(name: &str, files: &[(&str, String)]) -> Result<Repo, Box<dyn Error>> {
    let root = Repo(scratch(name)?);
    for (rel, body) in files {
        let p = root.0.join(rel);
        std::fs::create_dir_all(p.parent().ok_or("a file at the root")?)?;
        std::fs::write(p, body)?;
    }
    Ok(root)
}

/// Exit code, stdout, stderr.
fn run(root: &Path, args: &[&str]) -> Result<(i32, String, String), Box<dyn Error>> {
    let out = Command::new(env!("CARGO_BIN_EXE_tidemark")).args(args).arg("--root").arg(root).output()?;
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    Ok((out.status.code().unwrap_or(-1), text(&out.stdout), text(&out.stderr)))
}

fn json(text: &str) -> Result<serde_json::Value, Box<dyn Error>> {
    Ok(serde_json::from_str(text)?)
}

/// What `pointer` names in `v`, or `null`.
fn at<'a>(v: &'a serde_json::Value, pointer: &str) -> &'a serde_json::Value {
    static NULL: serde_json::Value = serde_json::Value::Null;
    v.pointer(pointer).unwrap_or(&NULL)
}

const GATE: &str = "export async function lookup(req, allowed) {\n  await assertAllowed(req, allowed);\n  return req.id;\n}\n\
                    async function assertAllowed(req, allowed) {\n  if (!allowed) throw new Error(\"denied\");\n}\n";

fn pin_test(name: &str) -> String {
    format!(
        "import {{ readFileSync }} from \"node:fs\";\ntest(\"{name}\", () => {{\n  \
         assert.match(readFileSync(new URL(\"../src/gate.mjs\", import.meta.url), \"utf8\"), /await assertAllowed\\(req, allowed\\);/);\n}});\n"
    )
}

fn config(commands: serde_json::Value) -> String {
    serde_json::json!({ "mutate": { "commands": commands } }).to_string()
}

/// Every file under `root`, by path.
fn snapshot(root: &Path) -> Result<BTreeMap<PathBuf, Vec<u8>>, Box<dyn Error>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d)? {
            let p = e?.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                out.insert(p.clone(), std::fs::read(&p)?);
            }
        }
    }
    Ok(out)
}

#[test]
fn a_pin_only_test_lets_the_guard_survive_a_behaviour_test_kills_it_and_a_recorded_survivor_passes() -> Outcome {
    // "Behaviour" here: the command fails when the statement no longer stands alone on its line.
    let behaves =
        ["sh", "-c", "test -f \"$0\" && grep -qxF '  await assertAllowed(req, allowed);' ../src/gate.mjs", "{file}"];
    let commands = serde_json::json!([
        { "tests": ["test/pin.test.mjs"], "run": ["true"], "timeout": 60 },
        { "tests": ["test/behaviour.test.mjs"], "cwd": "test", "run": behaves },
        { "tests": ["test/red.test.mjs"], "run": ["false"] },
    ]);
    let r = repo(
        "ratchet",
        &[
            (".tidemark/config.json", config(commands)),
            ("src/gate.mjs", GATE.to_owned()),
            ("test/pin.test.mjs", pin_test("the gate is asked")),
            ("test/behaviour.test.mjs", pin_test("refused")),
            ("test/red.test.mjs", pin_test("red")),
        ],
    )?;
    let before = snapshot(&r.0)?;

    let (code, out, err) = run(&r.0, &["mutate", "--format", "json"])?;
    assert_eq!(code, 1, "{err}");
    let report = json(&out)?;
    let by: BTreeMap<String, String> = at(&report, "/mutants")
        .as_array()
        .ok_or("no mutants")?
        .iter()
        .map(|m| {
            (
                format!("{}:{}", at(m, "/test"), at(m, "/op")).replace('"', ""),
                at(m, "/result").to_string().replace('"', ""),
            )
        })
        .collect();
    assert_eq!(by.get("test/pin.test.mjs:guard").map(String::as_str), Some("survived"));
    assert_eq!(by.get("test/behaviour.test.mjs:guard").map(String::as_str), Some("killed"));
    assert_eq!(at(&report, "/skipped/0/test"), "test/red.test.mjs");
    assert_eq!(at(&report, "/skipped/0/reason"), "fails unmutated (fail)");
    assert_eq!(at(&report, "/summary/survived").as_u64(), Some(1));
    assert_eq!(at(&report, "/fresh").as_u64(), Some(1));
    assert_eq!(snapshot(&r.0)?, before, "the original checkout is never written");

    assert_eq!(run(&r.0, &["mutate", "--record", "--accept-new"])?.0, 0);
    let baseline = json(&std::fs::read_to_string(r.0.join(".tidemark/baseline.json"))?)?;
    let keys: Vec<&String> = at(&baseline, "/entries").as_object().ok_or("no entries")?.keys().collect();
    assert_eq!(keys, ["mutation|survived|test/pin.test.mjs|src/gate.mjs guard await assertAllowed(req, allowed);"]);
    let (code, out, _) = run(&r.0, &["mutate"])?;
    assert_eq!(code, 0, "a recorded survivor is the mark, not news: {out}");
    assert!(out.contains("killed 1, survived 1; survival 50 %; 0 new survivor(s)"), "{out}");

    // `check` neither runs mutation nor drops its entries.
    assert_eq!(run(&r.0, &["baseline", "--accept-new"])?.0, 0);
    let after = std::fs::read_to_string(r.0.join(".tidemark/baseline.json"))?;
    assert!(after.contains("\"mutation|survived|"), "baseline keeps the mutation entries it did not judge: {after}");
    assert_eq!(run(&r.0, &["check"])?.0, 0);
    Ok(())
}

#[test]
fn plan_runs_nothing_and_a_test_with_no_command_is_skipped_not_counted() -> Outcome {
    let r = repo("plan", &[("src/gate.mjs", GATE.to_owned()), ("test/pin.test.mjs", pin_test("the gate is asked"))])?;
    let (code, out, _) = run(&r.0, &["mutate", "--plan", "--format", "json"])?;
    assert_eq!(code, 0);
    let planned = json(&out)?;
    assert_eq!(at(&planned, "/0/text"), "  if (false) await assertAllowed(req, allowed);");
    assert_eq!(planned.as_array().map(Vec::len), Some(1));
    let (code, out, _) = run(&r.0, &["mutate", "--format", "json"])?;
    assert_eq!(code, 0);
    let report = json(&out)?;
    assert!(at(&report, "/skipped/0/reason").to_string().contains("no command"), "{report}");
    assert!(!r.0.join(".tidemark/baseline.json").exists(), "a run without --record writes nothing");
    Ok(())
}

#[test]
fn a_bad_option_or_setting_is_exit_2() -> Outcome {
    let r = repo("usage", &[(".tidemark/config.json", r#"{"mutate": {"comands": []}}"#.to_owned())])?;
    assert_eq!(run(&r.0, &["mutate", "--max", "0"])?.0, 2);
    let (code, _, err) = run(&r.0, &["mutate", "--plan"])?;
    assert_eq!(code, 2);
    assert!(err.contains("mutate.comands: unknown setting"), "{err}");
    assert_eq!(run(&r.0, &["mutate", "--help"])?.0, 0);
    Ok(())
}

/// Whether `pid` still runs; a zombie waiting to be reaped does not.
fn alive(pid: &str) -> Result<bool, Box<dyn Error>> {
    let out = Command::new("ps").args(["-o", "stat=", "-p", pid.trim()]).output()?;
    let stat = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    Ok(!stat.is_empty() && !stat.starts_with('Z'))
}

#[test]
fn a_process_a_test_leaves_behind_cannot_touch_the_copy_after_its_run() -> Outcome {
    let pids = Repo(scratch("pids")?);
    let pids = &pids.0;
    let (left, hung) = (pids.join("left"), pids.join("hung"));
    // A grandchild that sleeps, then writes into the copy — after its command
    // exited (`left`), or after its command timed out (`hung`).
    let late = "(sleep 2; echo corrupted > src/gate.mjs) &";
    let leaves = format!("{late} echo $! >> {}; exit 0", left.display());
    let hangs = format!("{late} echo $! >> {}; sleep 30", hung.display());
    let commands = serde_json::json!([
        { "tests": ["test/left.test.mjs"], "run": ["sh", "-c", leaves] },
        { "tests": ["test/hung.test.mjs"], "run": ["sh", "-c", hangs], "timeout": 0.5 },
    ]);
    let r = repo(
        "group",
        &[
            (".tidemark/config.json", config(commands)),
            ("src/gate.mjs", GATE.to_owned()),
            ("test/left.test.mjs", pin_test("left")),
            ("test/hung.test.mjs", pin_test("hung")),
        ],
    )?;
    let (code, out, err) = run(&r.0, &["mutate", "--format", "json"])?;
    let report = json(&out)?;
    assert_eq!(at(&report, "/skipped/0/reason"), "fails unmutated (timeout)", "{err}");
    assert_eq!(at(&report, "/mutants/0/result"), "survived");
    assert_eq!(code, 1);
    // The run is over: every grandchild it started is gone, so none writes later.
    let started = format!("{}{}", std::fs::read_to_string(&left)?, std::fs::read_to_string(&hung)?);
    assert_eq!(started.lines().count(), 3, "two runs of `left`, one of `hung`: {started}");
    for pid in started.lines() {
        assert!(!alive(pid)?, "a process a test left behind still runs: {pid}");
    }
    Ok(())
}
