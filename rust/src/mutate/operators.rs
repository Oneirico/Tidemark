//! Which bugs to plant, and where (#42). Pure: text and trees in, text out.
//!
//! A pin's assertion names the lines it claims to guard — its regex or string,
//! unescaped, is found in the target file. On each such line the mutants that
//! KEEP the pinned text come first, because they are what a pin cannot see
//! (ADR-0002 §2.2):
//!
//!   guard    the statement runs never: `if (false) …`, `if False: …`,
//!            `false && (…)` — the auth call made conditional, the `return`
//!            or `throw` that refuses skipped;
//!   discard  a re-assignment's result is dropped: `x = gate(x)` → `gate(x)` —
//!            the gate's answer thrown away;
//!   flip     one ordinary operator turned: `===`/`!==`, `>`/`>=`, `&&`/`||`,
//!            `true`/`false`, `ASC`/`DESC` — the pin may see this one.
//!
//! What a whole statement is, the syntax tree says; how one is wrapped is the
//! language pack's (`mutation` capability).
use std::sync::LazyLock;

use regex::Regex;
use tree_sitter::Node;

use crate::checks::context::SourceFile;
use crate::lang::mutation::Mutation;
use crate::lang::text_of;

#[cfg(test)]
mod tests;

/// One bug for one line: the operator's name and the line as planted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Op {
    pub op: String,
    pub text: String,
}

/// The runs of plain text in a regular expression's source, unescaped:
/// `a\(b\);\s*c` → `["a(b);", "c"]`; runs shorter than six are dropped.
pub fn plain_runs(source: &str) -> Vec<String> {
    let chars: Vec<char> = source.chars().collect();
    let mut runs = Vec::new();
    let mut cur = String::new();
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        match c {
            '\\' => {
                i = i.saturating_add(1);
                match chars.get(i) {
                    // `\s`, `\d`, `\b`, `\n` end a run; `\(` is a `(`.
                    Some(n) if n.is_ascii_alphanumeric() || *n == '_' => runs.push(std::mem::take(&mut cur)),
                    Some(n) => cur.push(*n),
                    None => {}
                }
            }
            '[' => {
                while chars.get(i).is_some_and(|c| *c != ']') {
                    i = i.saturating_add(if chars.get(i) == Some(&'\\') { 2 } else { 1 });
                }
                runs.push(std::mem::take(&mut cur));
            }
            '*' | '+' | '?' => {
                // The quantified character is not certain to be there.
                cur.pop();
                runs.push(std::mem::take(&mut cur));
            }
            '{' if counted(chars.get(i..).unwrap_or_default()) => {
                cur.pop();
                runs.push(std::mem::take(&mut cur));
                while chars.get(i).is_some_and(|c| *c != '}') {
                    i = i.saturating_add(1);
                }
            }
            '(' | ')' | '.' | '|' | '^' | '$' => runs.push(std::mem::take(&mut cur)),
            _ => cur.push(c),
        }
        i = i.saturating_add(1);
    }
    runs.push(cur);
    runs.into_iter().map(|r| r.trim().to_owned()).filter(|r| r.chars().count() >= 6).collect()
}

/// `{2}`, `{1,}`, `{,3}`: a quantifier, not a brace.
fn counted(from: &[char]) -> bool {
    let body: Vec<char> = from.iter().skip(1).take_while(|c| **c != '}').copied().collect();
    let closed = from.get(body.len().saturating_add(1)) == Some(&'}');
    closed && body.iter().filter(|c| **c == ',').count() <= 1 && body.iter().all(|c| c.is_ascii_digit() || *c == ',')
}

static CODE_PATH: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"\.(?:[cm]?[jt]sx?|py|jl|sh)$").ok());

/// The literal pieces of a pin's assertion worth looking for in the target, longest first.
pub fn fragments(assertion: &str, literal: &str) -> Vec<String> {
    let chars: Vec<char> = assertion.chars().collect();
    let code_path = |body: &str| CODE_PATH.as_ref().is_some_and(|re| re.is_match(body));
    let from_strings = strings(&chars)
        .into_iter()
        .filter(|(_, body)| body != literal && !code_path(body))
        .flat_map(|(prefix, body)| string_fragments(&prefix, &body));
    let found = regex_literals(&chars).into_iter().flat_map(|body| plain_runs(&body)).chain(from_strings);
    let mut unique: Vec<String> = Vec::new();
    for f in found {
        if !unique.contains(&f) {
            unique.push(f);
        }
    }
    // Stable: of two the same length, the first found comes first.
    unique.sort_by_key(|f| std::cmp::Reverse(f.chars().count()));
    unique
}

/// A Python raw string is a regex; any other string is text as written.
fn string_fragments(prefix: &str, body: &str) -> Vec<String> {
    if prefix.starts_with(['r', 'R']) {
        return plain_runs(body);
    }
    let text = unescape_quotes(body);
    if text.trim().chars().count() >= 6 { vec![text] } else { Vec::new() }
}

/// The bodies of `/…/flags` literals: a `/` not after a name, `)` or `]` (which would make it division).
fn regex_literals(chars: &[char]) -> Vec<String> {
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        let after_value =
            i.checked_sub(1).and_then(|p| chars.get(p)).is_some_and(|p| p.is_alphanumeric() || "_$)]".contains(*p));
        if c != '/' || after_value {
            i = i.saturating_add(1);
            continue;
        }
        match regex_body(chars, i.saturating_add(1)) {
            Some(end) if end > i.saturating_add(1) => {
                out.push(chars.get(i.saturating_add(1)..end).unwrap_or_default().iter().collect());
                i = end.saturating_add(1);
                while chars.get(i).is_some_and(|f| "dgimsuy".contains(*f)) {
                    i = i.saturating_add(1);
                }
            }
            _ => i = i.saturating_add(1),
        }
    }
    out
}

/// Where the regex body starting at `from` ends (the closing `/`), if it closes on its line.
fn regex_body(chars: &[char], from: usize) -> Option<usize> {
    let mut i = from;
    loop {
        match *chars.get(i)? {
            '/' => return Some(i),
            '\n' => return None,
            '\\' => {
                if chars.get(i.saturating_add(1)).is_none_or(|n| *n == '\n') {
                    return None;
                }
                i = i.saturating_add(2);
            }
            '[' => {
                i = i.saturating_add(1);
                loop {
                    match *chars.get(i)? {
                        ']' => break,
                        '\\' => i = i.saturating_add(2),
                        _ => i = i.saturating_add(1),
                    }
                }
                i = i.saturating_add(1);
            }
            _ => i = i.saturating_add(1),
        }
    }
}

/// Each quoted string on one line, with the letters before it (`r`, `b`, `f`): `(prefix, body)`.
fn strings(chars: &[char]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(&q) = chars.get(i) {
        if !matches!(q, '"' | '\'' | '`') {
            i = i.saturating_add(1);
            continue;
        }
        let Some(end) = string_end(chars, i) else {
            i = i.saturating_add(1);
            continue;
        };
        out.push((prefix(chars, i), chars.get(i.saturating_add(1)..end).unwrap_or_default().iter().collect()));
        i = end.saturating_add(1);
    }
    out
}

/// The closing quote of a non-empty string opened at `open`.
fn string_end(chars: &[char], open: usize) -> Option<usize> {
    let q = *chars.get(open)?;
    let mut i = open.saturating_add(1);
    loop {
        match *chars.get(i)? {
            '\n' => return None,
            c if c == q => return (i > open.saturating_add(1)).then_some(i),
            '\\' => {
                if chars.get(i.saturating_add(1)).is_none_or(|n| *n == '\n') {
                    return None;
                }
                i = i.saturating_add(2);
            }
            _ => i = i.saturating_add(1),
        }
    }
}

/// One or two of `rRbBfF` right before a quote, as a whole word.
fn prefix(chars: &[char], quote: usize) -> String {
    let letter = |i: usize| chars.get(i).is_some_and(|c| "rRbBfF".contains(*c));
    let word = |i: Option<usize>| i.and_then(|i| chars.get(i)).is_some_and(|c| c.is_alphanumeric() || *c == '_');
    for len in [2usize, 1] {
        let Some(start) = quote.checked_sub(len) else { continue };
        if (start..quote).all(letter) && !word(start.checked_sub(1)) {
            return chars.get(start..quote).unwrap_or_default().iter().collect();
        }
    }
    String::new()
}

fn unescape_quotes(body: &str) -> String {
    let mut out = String::new();
    let mut it = body.chars().peekable();
    while let Some(c) = it.next() {
        match (c, it.peek()) {
            ('\\', Some(n)) if matches!(n, '"' | '\'' | '`' | '\\') => {
                out.push(*n);
                it.next();
            }
            _ => out.push(c),
        }
    }
    out
}

/// The lines (0-based) of `lines` a pin names: those holding its longest fragment that is found at all.
pub fn pinned_lines(lines: &[String], assertion: &str, literal: &str) -> Vec<usize> {
    for piece in fragments(assertion, literal) {
        let hits: Vec<usize> = lines.iter().enumerate().filter(|(_, l)| l.contains(&piece)).map(|(i, _)| i).collect();
        if !hits.is_empty() {
            return hits;
        }
    }
    Vec::new()
}

/// The mutants of line `i` (0-based) of `file`, text-preserving first.
pub fn mutants_of(file: &SourceFile, i: usize) -> Vec<Op> {
    let Some(line) = file.raw.get(i) else { return Vec::new() };
    let mut out = Vec::new();
    if let Some(m) = file.pack.caps.mutation
        && let Some(found) = statement_at(file, i, m)
    {
        out.extend(wrapped(&found, line, &file.text, m));
    }
    out.extend(flip(line));
    out
}

/// A statement that is the whole of a line's code: from its first character to where it ends, on the line.
struct Found<'t> {
    node: Node<'t>,
    indent: usize,
    /// Byte column on the line where the statement ends.
    end: usize,
}

fn statement_at<'t>(file: &'t SourceFile, i: usize, m: &Mutation) -> Option<Found<'t>> {
    let tree = file.parsed().tree.as_ref()?;
    let line = file.raw.get(i)?;
    let indent = line.len().saturating_sub(line.trim_start().len());
    if indent == line.len() {
        return None;
    }
    let start: usize = file.raw.iter().take(i).map(|l| l.len().saturating_add(1)).sum();
    let at = start.saturating_add(indent);
    let mut node = tree.root_node().descendant_for_byte_range(at, at)?;
    while node.start_byte() == at {
        if (m.statement)(node) && node.end_position().row == i {
            return Some(Found { node, indent, end: node.end_position().column });
        }
        node = node.parent()?;
    }
    None
}

fn wrapped(found: &Found, line: &str, text: &str, m: &Mutation) -> Vec<Op> {
    let (Some(indent), Some(body), Some(rest)) =
        (line.get(..found.indent), line.get(found.indent..found.end), line.get(found.end..))
    else {
        return Vec::new();
    };
    let mut out = vec![Op { op: "guard".to_owned(), text: format!("{indent}{}{rest}", (m.guard)(body)) }];
    if let Some((name, value)) = (m.assignment)(found.node)
        && reads_itself(name, value, text)
    {
        out.push(Op {
            op: "discard".to_owned(),
            text: format!("{indent}{}{rest}", (m.discard)(text_of(&value, text))),
        });
    }
    out
}

/// `x = gate(x)`: the value reads the name it is assigned to, so dropping it
/// leaves the name as it was rather than undefined.
fn reads_itself(name: Node, value: Node, text: &str) -> bool {
    let wanted = text_of(&name, text);
    // Not as a member of something else: `a.x` does not read `x`.
    let member = |n: Node| n.start_byte().checked_sub(1).and_then(|b| text.as_bytes().get(b)) == Some(&b'.');
    crate::lang::gates::descendants(value)
        .into_iter()
        .any(|n| n.kind() == name.kind() && text_of(&n, text) == wanted && !member(n))
}

enum From {
    Text(&'static str),
    Word(&'static str),
}

const FLIPS: &[(From, &str)] = &[
    (From::Text(" === "), " !== "),
    (From::Text(" !== "), " === "),
    (From::Text(" == "), " != "),
    (From::Text(" != "), " == "),
    (From::Text(" >= "), " > "),
    (From::Text(" <= "), " < "),
    (From::Text(" > "), " >= "),
    (From::Text(" < "), " <= "),
    (From::Text(" && "), " || "),
    (From::Text(" || "), " && "),
    (From::Text(" and "), " or "),
    (From::Text(" or "), " and "),
    (From::Word("true"), "false"),
    (From::Word("false"), "true"),
    (From::Word("True"), "False"),
    (From::Word("False"), "True"),
    (From::Word("DESC"), "ASC"),
    (From::Word("ASC"), "DESC"),
];

static TRAILING_COMMENT: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"\s(?://|#)\s").ok());

/// The first operator of `FLIPS` the line's code holds, turned; a trailing comment is not code.
fn flip(line: &str) -> Option<Op> {
    let cut = TRAILING_COMMENT.as_ref().and_then(|re| re.find(line)).map_or(line.len(), |m| m.start());
    let code = line.get(..cut)?;
    for (from, to) in FLIPS {
        let Some((at, len)) = (match from {
            From::Text(t) => code.find(t).map(|at| (at, t.len())),
            From::Word(w) => word_at(code, w).map(|at| (at, w.len())),
        }) else {
            continue;
        };
        let found = line.get(at..at.saturating_add(len))?.trim();
        let text = format!("{}{to}{}", line.get(..at)?, line.get(at.saturating_add(len)..)?);
        return Some(Op { op: format!("flip {found}"), text });
    }
    None
}

/// Where `word` first stands alone in `code`.
fn word_at(code: &str, word: &str) -> Option<usize> {
    let wordy = |c: char| c.is_alphanumeric() || c == '_';
    code.match_indices(word).map(|(at, _)| at).find(|&at| {
        let before = code.get(..at).and_then(|s| s.chars().next_back());
        let after = code.get(at.saturating_add(word.len())..).and_then(|s| s.chars().next());
        !before.is_some_and(wordy) && !after.is_some_and(wordy)
    })
}
