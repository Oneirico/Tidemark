//! Each rule over one command or one entry, as text: no program is run and
//! no package is looked up.
use std::sync::LazyLock;

use regex::{Match, Regex};

use super::data::{only_prints, only_reads};
use super::shell::Command;

/// A download piped into a shell or an interpreter, `sudo` or a path before it.
static PIPED: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(?:curl|wget|iwr|irm|invoke-webrequest|invoke-restmethod)\b[^|;&]*\|\s*(?:sudo\s+(?:-\S+\s+)*)?(?:\S*/)?(?:sh|bash|zsh|dash|ksh|fish|python[0-9.]*|node|perl|ruby|pwsh|powershell|iex|invoke-expression)\b",
    )
    .ok()
});

/// A download a shell runs without a pipe: `bash <(curl …)`, `sh -c "$(wget …)"`.
static SUBSTITUTED: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:sh|bash|zsh|dash|ksh|source|eval)\b[^|;&]*?(?:<\(|\$\(|`)\s*(?:curl|wget)\b[^)`]*").ok()
});

/// Whether what the download is piped into, with `rest` after it, takes it as data.
fn reads_data(found: &str, rest: &str) -> bool {
    found.rsplit_once('|').is_some_and(|(_, interpreter)| only_reads(interpreter, rest))
}

/// The download and what runs it, spaces collapsed, if `text` has one.
pub fn pipes_to_shell(text: &str) -> Option<String> {
    let runs =
        |m: &Match| !reads_data(m.as_str(), text.get(m.end()..).unwrap_or_default()) && !only_prints(text, m.range());
    let found = [&PIPED, &SUBSTITUTED].into_iter().find_map(|re| re.as_ref()?.find_iter(text).find(runs))?;
    Some(collapsed(found.as_str()))
}

/// The same, of each download that a line break falls inside, with the 0-based
/// line it starts on. Not one that a line of it says alone: that line is read too.
pub fn wrapped_pipes(command: &Command) -> Vec<(usize, String)> {
    let found =
        [&PIPED, &SUBSTITUTED].into_iter().filter_map(|re| re.as_ref()).flat_map(|re| re.find_iter(&command.code));
    found
        .filter(|m| !reads_data(m.as_str(), command.text.get(m.end()..).unwrap_or_default()))
        .filter(|m| command.lines(m.range()).all(|line| pipes_to_shell(line).is_none()))
        .filter_map(|m| Some((command.row(m.start()), collapsed(command.text.get(m.range())?))))
        .collect()
}

fn collapsed(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Programs that run the script named as their first argument.
const INTERPRETERS: &[&str] = &[
    "sh", "bash", "zsh", "dash", "node", "bun", "tsx", "ts-node", "python", "python3", "ruby", "perl", "pwsh", "php",
    "lua",
];

/// Words before the program: a wrapper, or a variable set for it.
const WRAPPERS: &[&str] = &["env", "sudo", "exec", "time", "nohup", "command"];

/// Folders that hold what an install or a build makes, never committed: a
/// path into one is not judged.
const BUILT: &[&str] = &["node_modules", "dist", "build", "out", "target", ".venv", "venv", "vendor"];

/// The variables a hook or a server is given for the project's root.
const ROOT: &[&str] = &["$CLAUDE_PROJECT_DIR/", "${CLAUDE_PROJECT_DIR}/", "${workspaceFolder}/", "$PWD/", "${PWD}/"];

/// What ends one simple command and starts the next.
const SEPARATORS: [char; 9] = ['|', ';', '&', '(', ')', '<', '>', '`', '\n'];

/// `(as written, path from the root)` of each script `text` runs from the
/// repository: a program given by a path (`./x.sh`), or the script an
/// interpreter is given (`node x.mjs`). A program named without a `/` is
/// looked up on `PATH`, and a file a command only reads or writes is not run.
pub fn scripts(text: &str, cwd: Option<&str>) -> Vec<(String, String)> {
    let unquoted: String = text.chars().filter(|c| !matches!(c, '"' | '\'')).collect();
    let segments = unquoted.split(SEPARATORS);
    segments.filter_map(run_by).filter_map(|word| Some((word.to_owned(), script(word, cwd)?))).collect()
}

/// The variable a plugin's hook is given for the plugin's root.
const PLUGIN_ROOT: &[&str] = &["$CLAUDE_PLUGIN_ROOT/", "${CLAUDE_PLUGIN_ROOT}/"];

/// The scripts a plugin's hook runs from the plugin's root, as written, each
/// with its path from every one of `roots`.
pub fn plugin_scripts(text: &str, roots: &[String]) -> Vec<(String, Vec<String>)> {
    let unquoted: String = text.chars().filter(|c| !matches!(c, '"' | '\'')).collect();
    let words = unquoted.split(SEPARATORS).filter_map(run_by);
    let from_root = words.filter_map(|w| Some((w, PLUGIN_ROOT.iter().find_map(|r| w.strip_prefix(r))?)));
    from_root
        .map(|(word, rest)| (word.to_owned(), roots.iter().filter_map(|root| script(rest, Some(root))).collect()))
        .collect()
}

/// Whether what `before` ends with leaves the next word to name a program: the
/// start of a command, or `sudo A=1 B=2`.
pub fn awaits_program(before: &str) -> bool {
    let last = before.rsplit(['|', ';', '&', '(']).next().unwrap_or_default();
    last.split_whitespace().all(|w| WRAPPERS.contains(&w) || w.contains('='))
}

/// The word of one simple command that names what it runs from a file.
fn run_by(segment: &str) -> Option<&str> {
    let mut words = segment.split_whitespace().skip_while(|w| WRAPPERS.contains(w) || w.contains('='));
    let program = words.next()?;
    if program.contains('/') {
        return Some(program);
    }
    if !INTERPRETERS.contains(&program) {
        return None;
    }
    // `-c`, `-e`, `-m`: code or a module, not a file. Other options come before the script.
    let first = words.find(|w| !w.starts_with('-') || matches!(*w, "-c" | "-e" | "-m"))?;
    (!first.starts_with('-')).then_some(first)
}

fn script(word: &str, cwd: Option<&str>) -> Option<String> {
    let (rooted, rest) = match ROOT.iter().find_map(|r| word.strip_prefix(r)) {
        Some(rest) => (true, rest),
        None => (false, word),
    };
    // Absolute, home, another variable, a URL or a glob: not the tree's.
    if rest.starts_with(['/', '~']) || rest.contains(['$', ':', '*', '?', '=', '{', '%']) {
        return None;
    }
    let base = cwd.filter(|_| !rooted).unwrap_or_default();
    let path = normalise(base, rest)?;
    let built = path.split('/').any(|part| BUILT.contains(&part));
    (!built).then_some(path)
}

/// `rest` from `base`, `.` and `..` resolved; None when it leaves the root.
fn normalise(base: &str, rest: &str) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    for part in base.split('/').chain(rest.split('/')) {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            _ => parts.push(part),
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// Whether a permission entry allows every shell command.
pub fn allows_all(entry: &str) -> bool {
    let entry = entry.trim();
    let Some((tool, inner)) = entry.strip_suffix(')').and_then(|e| e.split_once('(')) else {
        return matches!(entry, "*" | "Bash" | "PowerShell");
    };
    matches!(tool.trim(), "Bash" | "PowerShell") && matches!(inner.trim(), "" | "*" | "**" | ":*" | "*:*")
}

/// Launchers that fetch a package and run it.
fn launcher(words: &[String]) -> Option<(bool, &[String])> {
    let name = |w: &String| w.rsplit('/').next().map(str::to_owned).unwrap_or_default();
    let first = words.first().map(name)?;
    let second = words.get(1).map(String::as_str);
    let rest = |n: usize| words.get(n..).unwrap_or_default();
    match (first.trim_end_matches(".cmd"), second) {
        ("npx" | "bunx" | "pnpx", _) => Some((false, rest(1))),
        ("pnpm" | "yarn" | "bun", Some("dlx" | "x")) => Some((false, rest(2))),
        ("uvx", _) => Some((true, rest(1))),
        ("pipx", Some("run")) => Some((true, rest(2))),
        ("uv", Some("tool")) if words.get(2).is_some_and(|w| w == "run") => Some((true, rest(3))),
        _ => None,
    }
}

/// Options that take the next word as their value; the first four name the package.
const VALUED: &[&str] = &["--package", "-p", "--from", "--spec", "--with", "--python", "--registry", "--index-url"];

/// The package a server's words launch with no version, if any.
pub fn unpinned(words: &[String]) -> Option<String> {
    let (python, args) = launcher(words)?;
    let package = package(args)?;
    let local = package.starts_with(['.', '/', '~']) || package.contains(':');
    let pinned = if python { python_pinned(&package) } else { npm_pinned(&package) };
    (!local && !pinned).then_some(package)
}

fn package(args: &[String]) -> Option<String> {
    let mut words = args.iter();
    // The first word that is not an option is the package; after it come the
    // server's own arguments, which are not read.
    while let Some(word) = words.next() {
        if let Some((flag, value)) = word.split_once('=').filter(|(f, _)| VALUED.contains(f)) {
            if names_package(flag) {
                return Some(value.to_owned());
            }
        } else if VALUED.contains(&word.as_str()) {
            let value = words.next()?;
            if names_package(word) {
                return Some(value.clone());
            }
        } else if !word.starts_with('-') {
            return Some(word.clone());
        }
    }
    None
}

fn names_package(flag: &str) -> bool {
    VALUED.get(..4).is_some_and(|named| named.contains(&flag))
}

/// Dist-tags: a version that moves.
fn floating(version: &str) -> bool {
    matches!(version, "" | "latest" | "next" | "*" | "x")
}

fn npm_pinned(package: &str) -> bool {
    let name = package.strip_prefix('@').unwrap_or(package);
    name.split_once('@').is_some_and(|(_, version)| !floating(version))
}

fn python_pinned(package: &str) -> bool {
    match package.split_once("==").or_else(|| package.split_once('@')) {
        Some((_, version)) => !floating(version.trim_start_matches('=')),
        None => false,
    }
}
