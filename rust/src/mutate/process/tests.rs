#![cfg(unix)]
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use super::*;

struct Dir(PathBuf);
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn dir() -> Dir {
    static N: AtomicU32 = AtomicU32::new(0);
    let d = std::env::temp_dir().join(format!(
        "tidemark-process-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    Dir(d)
}

fn sh(script: &str, cwd: &Path, timeout: Duration) -> Outcome {
    run(&["sh".to_owned(), "-c".to_owned(), script.to_owned()], cwd, timeout, true)
}

/// Whether `pid` still runs. A zombie waiting for its new parent to reap it
/// does not; one that is killed takes a moment to go on a busy machine (macOS
/// shows it as exiting), and one that was not has most of its 30 s left.
fn alive(pid: &str) -> bool {
    let runs = || {
        let out = Command::new("ps").args(["-o", "stat=", "-p", pid.trim()]).output().unwrap();
        let stat = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        !stat.is_empty() && !stat.starts_with('Z')
    };
    let end = Instant::now() + Duration::from_secs(2);
    while runs() {
        if Instant::now() >= end {
            return true;
        }
    }
    false
}

// The grandchild is `sleep 30` started in the background; its pid is written
// before the command goes on, so the test knows whom to look for.

#[test]
fn on_timeout_the_whole_group_is_killed_not_just_the_command() {
    let d = dir();
    let started = Instant::now();
    let o = sh("sleep 30 & echo $! > grandchild; sleep 30", &d.0, Duration::from_millis(500));
    assert_eq!(o.exit, Exit::Timeout);
    // The grandchild held the output pipe: had it lived, the run would have waited out `DRAIN`.
    assert!(started.elapsed() < Duration::from_secs(4), "{:?}", started.elapsed());
    let pid = std::fs::read_to_string(d.0.join("grandchild")).unwrap();
    assert!(!alive(&pid), "the process the command left behind still runs: {pid}");
}

#[test]
fn on_exit_what_the_command_left_running_is_killed_too() {
    let d = dir();
    let o = sh("sleep 30 & echo $! > grandchild; echo out; echo err >&2; exit 0", &d.0, Duration::from_secs(30));
    assert_eq!(o.exit, Exit::Pass);
    assert_eq!(o.output, "out\nerr\n");
    let pid = std::fs::read_to_string(d.0.join("grandchild")).unwrap();
    assert!(!alive(&pid), "the process the command left behind still runs: {pid}");
}

#[test]
fn work_the_command_waits_for_is_done_and_the_exit_code_is_read() {
    let d = dir();
    // The nearest case: a background child the command waits for finishes its write.
    let o = sh("(echo done > file) & wait; test \"$CI\" = 1", &d.0, Duration::from_secs(30));
    assert_eq!(o.exit, Exit::Pass);
    assert_eq!(std::fs::read_to_string(d.0.join("file")).unwrap(), "done\n");
    assert_eq!(sh("exit 3", &d.0, Duration::from_secs(30)).exit, Exit::Fail);
    let missing = run(&["tidemark-no-such-program".to_owned()], &d.0, Duration::from_secs(30), true);
    assert_eq!(missing.exit, Exit::Error);
    assert!(missing.error.unwrap().contains("tidemark-no-such-program"));
    assert_eq!(run(&[], &d.0, Duration::from_secs(1), true).exit, Exit::Error);
}

#[test]
fn no_shell_stands_between_the_config_and_the_program() {
    let d = dir();
    // `$HOME` and `;` reach the program as written.
    let o = run(&["echo".to_owned(), "$HOME; x".to_owned()], &d.0, Duration::from_secs(30), true);
    assert_eq!((o.exit, o.output.as_str()), (Exit::Pass, "$HOME; x\n"));
}
