//! One test command, run to its end or its timeout (#42, ADR-0003 §2.1).
//!
//! The JavaScript's timeout ended the direct child only: a process the suite
//! left behind — a server, a watcher, a `sleep && write` — lived on and could
//! still touch the copy while later mutants ran, and so decide their results.
//! Here each command starts a process group of its own, and the whole group is
//! killed when the command times out AND when it exits, so nothing it started
//! outlives its run.
//!
//! Killing a group takes `kill(-pgid)`, which std does not offer and `unsafe`
//! (or `libc`) is not allowed: the group is killed by the system's `kill`
//! program, `kill -KILL -- -<pgid>`, which POSIX requires to exist. The group's
//! id is the command's pid, and an id is not reused while its group has a
//! member, so the signal reaches only what the command started. A process that
//! leaves the group (`setsid`) escapes it; nothing short of a container stops
//! that. If Tidemark itself is killed mid-run, the group outlives it: catching
//! a signal is not possible in safe std either.
//!
//! No shell: the configured argv is run as given, as the JavaScript did.
use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exit {
    Pass,
    Fail,
    Timeout,
    /// It could not be started.
    Error,
}

#[derive(Clone, Debug)]
pub struct Outcome {
    pub exit: Exit,
    pub ms: u64,
    /// Standard output then standard error.
    pub output: String,
    pub error: Option<String>,
}

// A test runner that finds itself inside another reports to the outer one and
// exits 0 whatever happened (`node --test` under `node --test`): the run would
// call every mutant a survivor.
const NESTED: &[&str] = &["NODE_TEST_CONTEXT"];
/// Output kept per stream; the rest is read and dropped, so a chatty suite cannot exhaust memory.
const KEEP: usize = 64 * 1024 * 1024;
/// How long to wait for the output once the group is gone.
const DRAIN: Duration = Duration::from_secs(5);
/// How often a run is looked at: at most this is added to a test file's run.
const POLL: Duration = Duration::from_millis(5);

/// Run `argv` in `cwd`, in a process group of its own, for at most `timeout`.
/// `set_ci`: the environment has no `CI`, so the command is told it runs in
/// one (the CLI reads the environment; this module does not).
pub fn run(argv: &[String], cwd: &Path, timeout: Duration, set_ci: bool) -> Outcome {
    let started = Instant::now();
    let elapsed = || u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let mut child = match spawn(argv, cwd, set_ci) {
        Ok(c) => c,
        Err(error) => return Outcome { exit: Exit::Error, ms: elapsed(), output: String::new(), error: Some(error) },
    };
    // From here every way out ends the group, a panic's unwinding included.
    let group = Group(child.id());
    let readers = [read_in_background(child.stdout.take()), read_in_background(child.stderr.take())];
    let status = wait(&mut child, started.checked_add(timeout));
    // On time or not, what the command left running goes with it.
    drop(group);
    let reaped = if status.is_none() { child.wait().err() } else { None };
    let output = collect(readers);
    let (exit, error) = match status {
        None => (Exit::Timeout, reaped.map(|e| e.to_string())),
        Some(Ok(s)) if s.success() => (Exit::Pass, None),
        Some(Ok(_)) => (Exit::Fail, None),
        Some(Err(e)) => (Exit::Error, Some(e.to_string())),
    };
    Outcome { exit, ms: elapsed(), output, error }
}

fn spawn(argv: &[String], cwd: &Path, set_ci: bool) -> Result<Child, String> {
    let (program, args) = argv.split_first().ok_or("an empty command")?;
    let mut cmd = Command::new(program);
    cmd.args(args).current_dir(cwd).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    if set_ci {
        cmd.env("CI", "1");
    }
    for k in NESTED {
        cmd.env_remove(k);
    }
    own_group(&mut cmd);
    cmd.spawn().map_err(|e| format!("{program}: {e}"))
}

/// The command's exit, or `None` when `deadline` came first.
fn wait(child: &mut Child, deadline: Option<Instant>) -> Option<std::io::Result<ExitStatus>> {
    loop {
        match child.try_wait() {
            Ok(Some(s)) => return Some(Ok(s)),
            Ok(None) if deadline.is_some_and(|d| Instant::now() >= d) => return None,
            Ok(None) => std::thread::sleep(POLL),
            Err(e) => return Some(Err(e)),
        }
    }
}

/// Standard output then standard error. A process that left the group may
/// hold a pipe open: its output is not waited for past `DRAIN`.
fn collect(readers: [JoinHandle<Vec<u8>>; 2]) -> String {
    let drained = Instant::now().checked_add(DRAIN);
    while readers.iter().any(|r| !r.is_finished()) && drained.is_some_and(|d| Instant::now() < d) {
        std::thread::sleep(POLL);
    }
    let [stdout, stderr] = readers.map(|r| if r.is_finished() { r.join().unwrap_or_default() } else { Vec::new() });
    format!("{}{}", String::from_utf8_lossy(&stdout), String::from_utf8_lossy(&stderr))
}

/// Read a stream to its end on a thread of its own: a stream left unread fills its pipe and stalls the command.
fn read_in_background<R: Read + Send + 'static>(stream: Option<R>) -> JoinHandle<Vec<u8>> {
    std::thread::spawn(move || stream.map(drain).unwrap_or_default())
}

fn drain<R: Read>(mut stream: R) -> Vec<u8> {
    let mut kept = Vec::new();
    let mut buf = [0u8; 8192];
    while let Ok(n) = stream.read(&mut buf) {
        if n == 0 {
            break;
        }
        let room = KEEP.saturating_sub(kept.len());
        kept.extend_from_slice(buf.get(..n.min(room)).unwrap_or_default());
    }
    kept
}

/// A process group, killed when dropped.
struct Group(u32);

impl Drop for Group {
    fn drop(&mut self) {
        kill_group(self.0);
    }
}

#[cfg(unix)]
fn own_group(cmd: &mut Command) {
    use std::os::unix::process::CommandExt;
    cmd.process_group(0);
}

#[cfg(not(unix))]
fn own_group(_cmd: &mut Command) {}

#[cfg(unix)]
fn kill_group(pgid: u32) {
    let target = format!("-{pgid}");
    // `/bin/kill` first: the PATH is the environment's, and the program must be the system's.
    for program in ["/bin/kill", "kill"] {
        let ran = Command::new(program)
            .args(["-KILL", "--", &target])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        // A group already empty is a failure of `kill`, and the right outcome.
        if ran.is_ok() {
            return;
        }
    }
    eprintln!("tidemark: no `kill` program could be run; what a test started may outlive it");
}

// No process groups to start: the command's tree is ended by its pid instead.
#[cfg(not(unix))]
fn kill_group(pid: u32) {
    let ran = Command::new("taskkill")
        .args(["/F", "/T", "/PID", &pid.to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    if ran.is_err() {
        eprintln!("tidemark: `taskkill` could not be run; what a test started may outlive it");
    }
}
