//! When a download piped into an interpreter is only data to it (#162):
//! `curl … | python3 -m json.tool` runs nothing the server says.
//!
//! A list of what is harmless, not of what is dangerous: there are too many
//! ways to run code (`os.system`, `subprocess`, `pickle`, `pty`) to name. So
//! only Python, only a program written out whole, and only one that uses the
//! modules here. Anything else is reported, and waived where it is meant.
use std::sync::LazyLock;

use regex::Regex;

/// Modules that read and write text, and lead to no other process.
const MODULES: &[&str] = &["json", "sys", "re", "csv", "math", "datetime", "collections", "itertools", "textwrap"];

/// Names that run code, or reach a module that was not imported by name.
const REACHES: &[&str] = &[
    "exec",
    "eval",
    "compile",
    "getattr",
    "globals",
    "locals",
    "vars",
    "modules",
    "os",
    "builtins",
    "breakpoint",
    "open",
    "help",
];

static TOOL: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"^\s+-m\s+json\.tool(?:\s|[|;&)]|$)").ok());
static PROGRAM: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"^\s+-c\s+").ok());
static IMPORT: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\bfrom\s+([\w.]+)\s+import\b|\bimport\s+([\w., \t]+)").ok());
static WORD: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"[A-Za-z_]\w*").ok());
/// What the answer is handed on to, when that may run it.
static RUN_NEXT: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"(?i)\|\s*(?:\S*/)?(?:sudo|env|xargs|exec|command|sh|bash|zsh|dash|ksh|fish|python[0-9.]*|node|perl|ruby|pwsh|powershell|iex|invoke-expression)\b").ok()
});

/// Whether `interpreter`, which a download is piped into, takes it as data,
/// given the `rest` of the command.
pub fn only_reads(interpreter: &str, rest: &str) -> bool {
    let name = interpreter.rsplit(['/', ' ']).next().unwrap_or_default();
    if !name.starts_with("python") {
        return false;
    }
    let after = match TOOL.as_ref().and_then(|re| re.find(rest)) {
        Some(tool) => rest.get(tool.start()..),
        None => PROGRAM
            .as_ref()
            .and_then(|re| re.find(rest))
            .and_then(|c| quoted(rest.get(c.end()..)?))
            .and_then(|(program, after)| harmless(program).then_some(after)),
    };
    after.is_some_and(|after| RUN_NEXT.as_ref().is_some_and(|re| !re.is_match(after)))
}

/// The quoted word `text` opens with, and what follows it; None when its end
/// is not here, or the shell writes a part of it (`$(…)`).
fn quoted(text: &str) -> Option<(&str, &str)> {
    let quote = text.chars().next().filter(|c| matches!(c, '\'' | '"'))?;
    let body = text.get(1..)?;
    let mut escaped = false;
    for (at, c) in body.char_indices() {
        if escaped {
            escaped = false;
        } else if c == quote {
            let after = body.get(at + 1..)?;
            // `'a'"b"` is one word: the rest of the program follows.
            let ends = after.chars().next().is_none_or(|c| c.is_whitespace() || "|;&)".contains(c));
            return ends.then_some((body.get(..at)?, after));
        } else if quote == '"' && matches!(c, '$' | '`') {
            return None;
        } else {
            escaped = quote == '"' && c == '\\';
        }
    }
    None
}

/// Whether a Python program uses nothing but `MODULES`. A letter that is not
/// ASCII may be another spelling of one that is, so it may be any name.
fn harmless(program: &str) -> bool {
    let (Some(import), Some(word)) = (IMPORT.as_ref(), WORD.as_ref()) else { return false };
    let known = |module: &str| MODULES.contains(&module.trim().split(['.', ' ', '\t']).next().unwrap_or_default());
    let imports = import.captures_iter(program).all(|c| match (c.get(1), c.get(2)) {
        (Some(from), _) => known(from.as_str()),
        (_, Some(list)) => list.as_str().split(',').all(known),
        _ => false,
    });
    program.is_ascii()
        && imports
        && word.find_iter(program).all(|w| !w.as_str().starts_with('_') && !REACHES.contains(&w.as_str()))
}
