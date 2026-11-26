//! One git process: arguments as a vector (never a shell), every setting that
//! could run a program switched off, a deadline, and no terminal.
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use super::GitError;

/// Per call, before any of the caller's arguments. Even an object read can
/// reach a program the repository names: `core.fsmonitor` (ls-files) is a
/// hook git runs, `log.showSignature` runs gpg, a pager or `diff.external` is
/// a program, and a hook path is a directory of them. `protocol.allow=never`
/// bars every transport, so a partial clone's missing blob is an error, not a
/// fetch. `core.untrackedCache=false` keeps ls-files from wanting to rewrite
/// the index. Paths are not quoted, so what git prints is the path.
const SAFE: &[&str] = &[
    "-c",
    "core.fsmonitor=false",
    "-c",
    "core.hooksPath=/dev/null",
    "-c",
    "log.showSignature=false",
    "-c",
    "core.pager=cat",
    "-c",
    "diff.external=",
    "-c",
    "core.quotePath=false",
    "-c",
    "core.untrackedCache=false",
    "-c",
    "protocol.allow=never",
    "--no-pager",
];

/// No prompt for anything; no opportunistic index write (`GIT_OPTIONAL_LOCKS`);
/// no system-wide config, which the repository's owner did not write either;
/// no lazy fetch of a promisor's object.
const ENV: &[(&str, &str)] = &[
    ("GIT_TERMINAL_PROMPT", "0"),
    ("GIT_OPTIONAL_LOCKS", "0"),
    ("GIT_PAGER", "cat"),
    ("PAGER", "cat"),
    ("GIT_CONFIG_NOSYSTEM", "1"),
    ("GIT_NO_LAZY_FETCH", "1"),
];

/// Programs, or config, a caller's environment could hand git: none is ours to
/// pass on. Config given through the environment would sit beside `SAFE`.
const UNSET: &[&str] = &[
    "GIT_EXTERNAL_DIFF",
    "GIT_SSH",
    "GIT_SSH_COMMAND",
    "GIT_ASKPASS",
    "SSH_ASKPASS",
    "GIT_PROXY_COMMAND",
    "GIT_EDITOR",
    "GIT_CONFIG_PARAMETERS",
    "GIT_CONFIG_COUNT",
];

/// Long enough for `ls-tree -r` of a large monorepo; short enough that a gate
/// does not hang on a git that waits for something.
const TIMEOUT: Duration = Duration::from_secs(120);

/// What one call may print: a reader of objects, not of everything.
const MAX_OUTPUT: u64 = 1024 * 1024 * 1024;

fn command(root: &Path, args: &[&str], stdin: bool) -> Command {
    let mut cmd = Command::new("git");
    cmd.args(SAFE).args(args).current_dir(root);
    cmd.stdin(if stdin { Stdio::piped() } else { Stdio::null() });
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    cmd.envs(ENV.iter().copied());
    for k in UNSET {
        cmd.env_remove(k);
    }
    cmd
}

/// Runs `git <SAFE> <args>` in `root`, feeding `input` on stdin; its stdout.
pub(super) fn git(root: &Path, args: &[&str], input: Option<Vec<u8>>) -> Result<Vec<u8>, GitError> {
    let name = args.first().copied().unwrap_or("git");
    let mut child = command(root, args, input.is_some()).spawn().map_err(|e| GitError(format!("git: {e}")))?;
    let writer = match (input, child.stdin.take()) {
        (Some(bytes), Some(mut stdin)) => Some(thread::spawn(move || stdin.write_all(&bytes))),
        _ => None,
    };
    let out = child.stdout.take().map(|s| thread::spawn(move || drain(s)));
    let err = child.stderr.take().map(|s| thread::spawn(move || drain(s)));
    let status = wait(&mut child, name)?;
    let stderr = joined(err, name)?;
    if !status.success() {
        // A write that failed because git stopped reading is git's to explain.
        let text = String::from_utf8_lossy(&stderr);
        let first = text.trim().lines().next().unwrap_or_default().to_owned();
        return Err(GitError(if first.is_empty() { format!("git {name} failed") } else { first }));
    }
    match writer.map(JoinHandle::join) {
        Some(Ok(Err(e))) => return Err(GitError(format!("git {name}: writing its input: {e}"))),
        Some(Err(_)) => return Err(GitError(format!("git {name}: its input could not be written"))),
        _ => {}
    }
    let stdout = joined(out, name)?;
    if stdout.len() as u64 >= MAX_OUTPUT {
        return Err(GitError(format!("git {name} printed more than {MAX_OUTPUT} bytes")));
    }
    Ok(stdout)
}

/// Waits for git until the deadline, and ends it there.
fn wait(child: &mut Child, name: &str) -> Result<ExitStatus, GitError> {
    let deadline = Instant::now() + TIMEOUT;
    let mut pause = Duration::from_millis(1);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) if Instant::now() >= deadline => {
                // Killing git closes its pipes, so the readers return.
                let stopped = child.kill().and_then(|()| child.wait());
                let note = stopped.err().map(|e| format!(", and could not be stopped: {e}")).unwrap_or_default();
                return Err(GitError(format!("git {name} took longer than {}s{note}", TIMEOUT.as_secs())));
            }
            Ok(None) => {}
            Err(e) => return Err(GitError(format!("git {name}: {e}"))),
        }
        thread::sleep(pause);
        pause = (pause * 2).min(Duration::from_millis(20));
    }
}

type Reader = Option<JoinHandle<std::io::Result<Vec<u8>>>>;

fn joined(reader: Reader, name: &str) -> Result<Vec<u8>, GitError> {
    match reader.map(JoinHandle::join) {
        None => Ok(Vec::new()),
        Some(Ok(Ok(bytes))) => Ok(bytes),
        Some(Ok(Err(e))) => Err(GitError(format!("git {name}: reading its output: {e}"))),
        Some(Err(_)) => Err(GitError(format!("git {name}: its output could not be read"))),
    }
}

fn drain(source: impl Read) -> std::io::Result<Vec<u8>> {
    let mut buf = Vec::new();
    source.take(MAX_OUTPUT).read_to_end(&mut buf)?;
    Ok(buf)
}
