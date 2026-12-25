//! When a download piped into an interpreter is only data to it (#162):
//! `curl … | python3 -m json.tool` runs nothing the server says.
//!
//! A list of what is harmless, not of what is dangerous: there are too many
//! ways to run code (`os.system`, `subprocess`, `pickle`, `pty`) to name. So
//! only Python, only a program written out whole, and only one that uses the
//! modules here. Anything else is reported, and waived where it is meant.
use std::ops::Range;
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

/// Whether the download at `at` is only text that `echo` or `printf` shows:
/// `echo 'Install it: curl … | sh'`. Strict where the text may still run: in a
/// substitution, piped on, written to a file, or continued on the next line.
pub fn only_prints(text: &str, at: Range<usize>) -> bool {
    let (Some(before), Some(from)) = (text.get(..at.start), text.get(at.start..)) else { return false };
    let Some((quote, program)) = quoted_by(before) else { return false };
    let Some(end) = closing(from, quote).filter(|end| at.start + end >= at.end) else { return false };
    let (shown, after) = (from.get(..end).unwrap_or_default(), from.get(end + 1..).unwrap_or_default());
    let substitutes = |part: &str| ["$(", "<(", ">(", "`"].iter().any(|s| part.contains(s));
    matches!(program, "echo" | "printf")
        && !substitutes(before)
        && !substitutes(shown)
        && !after.contains(['|', '>', '\\', '`', '('])
}

/// The quote `before` leaves open, and the program whose argument it is in.
fn quoted_by(before: &str) -> Option<(char, &str)> {
    let mut quote = None;
    let mut escaped = false;
    let mut command = 0usize;
    for (i, c) in before.char_indices() {
        match quote {
            _ if escaped => escaped = false,
            _ if c == '\\' && quote != Some('\'') => escaped = true,
            Some(open) if c == open => quote = None,
            None if matches!(c, '\'' | '"') => quote = Some(c),
            None if matches!(c, ';' | '|' | '&' | '\n') => command = i + 1,
            _ => {}
        }
    }
    Some((quote?, before.get(command..)?.split_whitespace().next()?))
}

/// Where `quote` is closed in `text`, which it is open at the start of.
fn closing(text: &str, quote: char) -> Option<usize> {
    let mut escaped = false;
    for (i, c) in text.char_indices() {
        if escaped {
            escaped = false;
        } else if c == quote {
            return Some(i);
        } else {
            escaped = c == '\\' && quote == '"';
        }
    }
    None
}
