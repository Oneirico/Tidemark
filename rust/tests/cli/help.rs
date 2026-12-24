//! `--help`, the version, a mistyped word and `explain` (#156), on the binary
//! itself: what is on stdout, what is on stderr, and the exit code.
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use super::Repo;

const SHARED: &[&str] = &["check", "report", "baseline", "checks", "schema", "languages", "init", "help", "version"];
const OWN: &[&str] = &["explain", "mutate", "impact", "overview", "hook", "merge-baseline", "mcp"];

fn tidemark(dir: &Path, args: &[&str]) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_tidemark"));
    c.args(args).current_dir(dir).stdin(Stdio::null());
    c
}

/// Exit code, stdout, stderr.
fn run(dir: &Path, args: &[&str]) -> (i32, String, String) {
    let out = tidemark(dir, args).output().unwrap();
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    (out.status.code().unwrap_or(-1), text(&out.stdout), text(&out.stderr))
}

#[test]
fn help_is_on_stdout_and_exits_0_alone_and_after_every_command() {
    let d = Repo::new("help-every");
    let (_, whole, _) = run(&d.dir, &["help"]);
    assert!(whole.starts_with("tidemark <command> [options]\n"), "{whole}");
    for flag in ["--help", "-h"] {
        assert_eq!(run(&d.dir, &[flag]), (0, whole.clone(), String::new()), "{flag}");
        for command in SHARED {
            assert_eq!(run(&d.dir, &[command, flag]), (0, whole.clone(), String::new()), "{command} {flag}");
        }
        for command in OWN {
            let (code, out, err) = run(&d.dir, &[command, flag]);
            assert_eq!((code, err.as_str()), (0, ""), "{command} {flag}");
            assert!(out.starts_with(&format!("tidemark {command} ")), "{command} {flag}: {out}");
        }
    }
    assert!(std::fs::read_dir(&d.dir).unwrap().next().is_none(), "`init --help` and `baseline --help` write nothing");
}

#[test]
fn help_does_not_wait_for_stdin() {
    let d = Repo::new("help-stdin");
    for args in [&["hook", "--help"][..], &["hook", "edit", "-h"], &["mcp", "--help"]] {
        let mut child = tidemark(&d.dir, args).stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();
        let _held_open = child.stdin.take();
        let (ended, end) = mpsc::channel();
        std::thread::spawn(move || ended.send(child.wait().unwrap().code()));
        assert_eq!(end.recv_timeout(Duration::from_secs(30)), Ok(Some(0)), "{args:?}");
    }
}

#[test]
fn a_value_named_like_help_or_a_version_is_a_value() {
    let d = Repo::new("help-values");
    std::fs::create_dir_all(d.dir.join("-h")).unwrap();
    std::fs::write(d.dir.join("-h/bad.js"), "function (\n").unwrap();
    let (code, out, _) = run(&d.dir, &["check", "--root", "-h", "--format", "json"]);
    assert!(code == 1 && out.contains("bad.js"), "{out}");
    let (code, out, _) = run(&d.dir, &["report", "--root", "-h", "--output", "help"]);
    assert_eq!((code, out.as_str()), (0, ""));
    assert!(std::fs::read_to_string(d.dir.join("help")).unwrap().contains("bad.js"));
    let (code, _, err) = run(&d.dir, &["check", "--output", "--help"]);
    assert_eq!((code, err.as_str()), (2, "tidemark: --output needs a value\n"));
}

#[test]
fn every_spelling_of_version_prints_the_same() {
    let d = Repo::new("help-version");
    for args in [&["--version"][..], &["-V"], &["version"]] {
        assert_eq!(run(&d.dir, args), (0, format!("{}\n", env!("CARGO_PKG_VERSION")), String::new()), "{args:?}");
    }
}

#[test]
fn a_mistyped_word_exits_2_on_stderr_with_the_nearest() {
    let d = Repo::new("help-typo");
    for (args, says) in [
        (&["chekc"][..], "did you mean check? `tidemark --help`"),
        (&["check", "--chnaged"], "did you mean --changed? `tidemark --help`"),
        (&["impact", "--bsae", "main"], "did you mean --base? `tidemark impact --help`"),
        (&["mcp", "--rot", "x"], "did you mean --root? `tidemark mcp --help`"),
        (&["explain", "siez"], "did you mean size? `tidemark checks`"),
    ] {
        let (code, out, err) = run(&d.dir, args);
        assert_eq!((code, out.as_str()), (2, ""), "{args:?}");
        assert!(err.contains(says), "{args:?}: {err}");
    }
    let (code, _, err) = run(&d.dir, &["deploy"]);
    assert!(code == 2 && !err.contains("did you mean") && err.contains("`tidemark --help`"), "{err}");
}

#[test]
fn every_listed_check_is_explained() {
    let d = Repo::new("help-explain");
    let (_, listed, _) = run(&d.dir, &["checks"]);
    let ids: Vec<&str> =
        listed.lines().filter(|l| !l.starts_with(' ')).filter_map(|l| l.split_whitespace().next()).collect();
    assert!(ids.contains(&"parse") && ids.len() > 40, "{ids:?}");
    for id in ids.into_iter().chain(["coverage", "mutation", "waivers", "sarif:semgrep-oss", "complexity/cyclomatic"]) {
        let (code, out, err) = run(&d.dir, &["explain", id]);
        assert_eq!((code, err.as_str()), (0, ""), "{id}");
        assert!(out.starts_with(&format!("{} — ", id.split('/').next().unwrap())), "{id}: {out}");
    }
}

/// `| head -1` closes the pipe; here it is closed before the first byte.
#[test]
fn a_closed_pipe_is_no_error() {
    let d = Repo::new("help-pipe");
    let mut runs = vec![vec!["--help"], vec!["version"], vec!["checks"], vec!["schema"], vec!["explain", "size"]];
    runs.extend(OWN.iter().map(|c| vec![*c, "--help"]));
    for args in runs {
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        let out = tidemark(&d.dir, &args).stdout(writer).stderr(Stdio::piped()).output().unwrap();
        assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).as_ref()), (Some(0), ""), "{args:?}");
    }
}

#[test]
fn a_failing_check_names_explain_in_text_and_not_in_json_or_sarif() {
    let d = Repo::new("help-hint");
    std::fs::write(d.dir.join("bad.js"), "function (\n").unwrap();
    let (code, out, _) = run(&d.dir, &["check"]);
    assert!(code == 1 && out.contains("`tidemark explain <check>`"), "{out}");
    for format in ["json", "sarif"] {
        let (code, out, _) = run(&d.dir, &["check", "--format", format]);
        assert!(code == 1 && !out.contains("tidemark explain"), "{out}");
    }
    std::fs::write(d.dir.join("bad.js"), "export const a = 1;\n").unwrap();
    let (code, out, _) = run(&d.dir, &["check"]);
    assert!(code == 0 && !out.contains("tidemark explain"), "{out}");
}
