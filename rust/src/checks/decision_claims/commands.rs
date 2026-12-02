//! Commands a document tells its reader to run (#147): `make x`, `just x`,
//! `cargo run --bin x`, a script run by path, in a code span or a fenced
//! shell block. What runs them is read from the repository; a runner the
//! repository has no file for (no Makefile, no justfile) is not judged.
use super::claims::{Claim, What, path};
use crate::lang::markdown::{Block, Kind};

/// The info strings of a fenced block that holds shell commands.
const SHELLS: [&str; 7] = ["sh", "bash", "shell", "zsh", "console", "shell-session", "sh-session"];
/// Of those, the ones that hold a session: only a prompted line is a command.
const SESSIONS: [&str; 3] = ["console", "shell-session", "sh-session"];
/// What runs a script named by its path.
const INTERPRETERS: [&str; 10] = ["node", "python", "python3", "bash", "sh", "zsh", "tsx", "ts-node", "deno", "bun"];
/// Words before a command that are not the command.
const PREFIXES: [&str; 4] = ["sudo", "time", "exec", "env"];

/// Whether a block is fenced shell.
pub fn is_shell(block: &Block) -> bool {
    matches!(&block.kind, Kind::Code { info: Some(info), .. } if shell_info(info).is_some())
}

fn shell_info(info: &str) -> Option<&'static str> {
    let lang = info.split_whitespace().next().unwrap_or_default().to_lowercase();
    SHELLS.iter().copied().find(|s| *s == lang)
}

/// What a runner word names, `words` the command as written.
pub fn runner(words: &[&str], dir: &str) -> Vec<(What, String)> {
    let first = words.first().copied().unwrap_or_default();
    let rest = words.get(1..).unwrap_or_default();
    let plain = |w: &&&str| !w.starts_with('-') && !w.contains('=');
    match first {
        // `-C dir` and `-f file` run another Makefile; `just -f`/`-d` likewise.
        "make" if !rest.iter().any(|w| ["-C", "-f", "--directory", "--file"].contains(w)) => {
            rest.iter().filter(plain).map(|t| (What::Target, (*t).to_owned())).collect()
        }
        "just" if !rest.iter().any(|w| w.starts_with("-f") || w.starts_with("-d") || w.starts_with("--justfile")) => {
            rest.iter().find(plain).map(|r| vec![(What::Recipe, (*r).to_owned())]).unwrap_or_default()
        }
        "cargo" if rest.first() == Some(&"run") => {
            let bin = rest.iter().position(|w| *w == "--bin").and_then(|i| rest.get(i + 1));
            bin.map(|b| vec![(What::Binary, (*b).to_owned())]).unwrap_or_default()
        }
        _ if INTERPRETERS.contains(&first) && !rest.contains(&"-m") && !rest.contains(&"-c") => {
            let script = rest.iter().find(|w| !w.starts_with('-') && **w != "run");
            script.and_then(|s| invoked(s, dir)).into_iter().collect()
        }
        _ if first.starts_with("./") => invoked(first, dir).into_iter().collect(),
        _ => Vec::new(),
    }
}

/// A script run by its path: `./build.sh` names it explicitly; `node a/b.mjs`
/// names it as a path does, only when its first folder is in the tree.
fn invoked(word: &str, dir: &str) -> Option<(What, String)> {
    let (candidates, name) = path(word, dir).or_else(|| {
        let name = word.strip_prefix("./")?.to_owned();
        Some((vec![(name.clone(), name.clone())], name))
    })?;
    let what = if word.starts_with("./") { What::Invoked { candidates } } else { What::Path { candidates } };
    Some((what, name))
}

/// The commands of a fenced shell block, one claim per name. A session's
/// output, a heredoc's body and what follows a `cd` are not read as paths.
pub fn fenced(block: &Block, dir: &str, command: impl Fn(&[&str], &str) -> Vec<(What, String)>) -> Vec<Claim> {
    let Kind::Code { info: Some(info), .. } = &block.kind else { return Vec::new() };
    let session = shell_info(info).is_some_and(|s| SESSIONS.contains(&s));
    let mut out = Vec::new();
    let mut moved = false;
    for (i, line) in joined(&block.text) {
        let line = line.trim();
        let line = match (session, line.strip_prefix("$ ").or_else(|| line.strip_prefix("% "))) {
            (_, Some(prompted)) => prompted,
            (true, None) => continue,
            (false, None) => line,
        };
        if line.contains("<<") {
            break;
        }
        let line = line.split(" #").next().unwrap_or(line);
        for part in line.split(['&', '|', ';']).map(str::trim).filter(|p| !p.is_empty() && !p.starts_with('#')) {
            let words: Vec<&str> = part.split_whitespace().map(|w| w.trim_matches(['"', '\''])).collect();
            let start = words.iter().position(|w| !w.contains('=') && !PREFIXES.contains(w)).unwrap_or(words.len());
            let words = words.get(start..).unwrap_or_default();
            moved |= words.first() == Some(&"cd");
            let line_no = block.lines.start.saturating_add(1).saturating_add(i);
            let claims = command(words, dir).into_iter().filter(|(what, _)| {
                // An install in a setup block is often a tool, not this repository's package.
                !matches!(what, What::Package(_))
                    && !(moved && matches!(what, What::Path { .. } | What::Invoked { .. }))
            });
            out.extend(claims.map(|(what, name)| Claim { what, name, line: line_no, at: 0 }));
        }
    }
    out
}

/// Lines with their `\` continuations joined, each with its index in the block.
fn joined(text: &str) -> Vec<(u32, String)> {
    let mut out: Vec<(u32, String)> = Vec::new();
    let mut open = false;
    for (i, line) in text.lines().enumerate() {
        let index = u32::try_from(i).unwrap_or(u32::MAX);
        let (body, continues) = match line.trim_end().strip_suffix('\\') {
            Some(body) => (body, true),
            None => (line, false),
        };
        match out.last_mut() {
            Some((_, last)) if open => last.push_str(body),
            _ => out.push((index, body.to_owned())),
        }
        open = continues;
    }
    out
}
