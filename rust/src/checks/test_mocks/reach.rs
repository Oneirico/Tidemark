//! What a mock reaches (#134): the test it is in force for, whether that test
//! calls what it replaced, and whether it replaced it at all. A stub of the
//! module's clock or settings while the test calls the module's real logic is
//! infrastructure; a spy that calls through watches the subject, it does not
//! stand in for it.
use regex::Regex;
use tree_sitter::Node;

use crate::lang::Span;
use crate::lang::testing::Mocks;

/// A call that is not a mock: where it starts, and what it calls, as written
/// with whitespace removed.
pub(super) struct Call {
    pub start: usize,
    pub callee: String,
}

/// Where a mock is in force. `whole` is every byte it may reach, for the
/// originals a test keeps; `live` is where a call meets the mock: after it,
/// until the test puts everything back.
pub(super) struct Reach {
    pub whole: Vec<(usize, usize)>,
    pub live: Vec<(usize, usize)>,
}

impl Reach {
    pub fn meets(&self, at: usize) -> bool {
        self.live.iter().any(|&(from, to)| from <= at && at < to)
    }
}

/// What a file holds that a mock's reach depends on.
pub(super) struct Layout<'a> {
    pub tests: &'a [Span],
    /// Named functions that are not tests: helpers and fixtures.
    pub helpers: &'a [(String, Span)],
    pub text: &'a str,
}

/// A mock is in force in the test it is in, or the test it decorates. One a
/// helper or a fixture makes reaches the tests that name it; one at the top
/// of the file, or in an unnamed hook, reaches the whole file.
pub(super) fn reach(call: Node, calls: &[Call], restores: &Regex, file: &Layout) -> Reach {
    let (at, end) = (call.start_byte(), call.end_byte());
    let until = |to: usize| {
        let cut = calls.iter().filter(|c| end <= c.start && c.start < to && restores.is_match(&c.callee));
        (end, cut.map(|c| c.start).min().unwrap_or(to))
    };
    let span = |s: &Span| (s.start_byte, s.end_byte);
    let holds = |s: &Span, at: usize| s.start_byte <= at && at < s.end_byte;
    if let Some(t) = file.tests.iter().filter(|t| holds(t, at)).min_by_key(|t| t.end_byte.saturating_sub(t.start_byte))
    {
        return Reach { whole: vec![span(t)], live: vec![until(t.end_byte)] };
    }
    let mut node = call.parent();
    while let Some(n) = node {
        // `@patch(…)` above a `def`: the definition it decorates.
        let decorated = n.child_by_field_name("definition").map(|d| d.start_byte());
        if let Some(t) = decorated.and_then(|d| file.tests.iter().find(|t| holds(t, d))) {
            return Reach { whole: vec![span(t)], live: vec![span(t)] };
        }
        node = n.parent();
    }
    let helper =
        file.helpers.iter().filter(|(_, s)| holds(s, at)).min_by_key(|(_, s)| s.end_byte.saturating_sub(s.start_byte));
    let Some((name, own)) = helper else {
        return Reach { whole: vec![(0, file.text.len())], live: vec![(0, file.text.len())] };
    };
    let users: Vec<(usize, usize)> = file
        .tests
        .iter()
        .filter(|t| names(file.text.get(t.start_byte..t.end_byte).unwrap_or(""), name))
        .map(span)
        .collect();
    let whole = std::iter::once(span(own)).chain(users.iter().copied()).collect();
    let live = std::iter::once(until(own.end_byte)).chain(users).collect();
    Reach { whole, live }
}

/// Whether `text` holds `name` as a word of its own: a parameter, or a bare call.
fn names(text: &str, name: &str) -> bool {
    let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '$');
    text.match_indices(name).any(|(at, _)| {
        let before = text.get(..at).and_then(|b| b.chars().next_back());
        let after = text.get(at.saturating_add(name.len())..).and_then(|a| a.chars().next());
        // `orders.lookup` is the module's, not the fixture `lookup`.
        !word(before) && before != Some('.') && !word(after)
    })
}

/// The first name of a callee: `orders` in `orders.place`, `Orders` in `Orders().place`.
pub(super) fn head(callee: &str) -> &str {
    callee.split(['.', '(', '?', '[']).next().unwrap_or(callee)
}

/// The last name of a callee: `place` in `orders.place` and `Orders().place`.
pub(super) fn last(callee: &str) -> &str {
    callee.rsplit(['.', '?']).next().unwrap_or(callee)
}

/// What a mock call is, for telling whether it calls through.
pub(super) struct Mocked<'a> {
    pub callee: &'a str,
    /// The mock call's own bytes.
    pub call: (usize, usize),
    /// Its arguments after the one naming the target: the stand-in, if any.
    pub rest: &'a str,
    /// Its arguments, whitespace removed.
    pub args: &'a str,
    pub name: &'a str,
}

/// Whether the mock calls the real `name` rather than standing in for it: a
/// spy no `mock…` method replaces, a `wraps=`, or a stand-in that calls the
/// original the test kept (`real = orders.place`, then `real(…)`).
pub(super) fn calls_through(mocks: &Mocks, m: &Mocked, text: &str, reach: &Reach, calls: &[Call]) -> bool {
    let matches = |re: &str, s: &str| Regex::new(re).is_ok_and(|r| r.is_match(s));
    if mocks.wraps.is_some_and(|w| matches(w, m.args)) {
        return true;
    }
    let in_scope = || calls.iter().filter(|c| reach.meets(c.start));
    if let Some(spies) = mocks.spies.filter(|s| matches(s.callee, m.callee)) {
        let chained = method_after(text.get(m.call.1..).unwrap_or(""));
        let replaced = chained.is_some_and(|c| matches(spies.replaces, c))
            || bound_to(text, m.call.0)
                .is_some_and(|v| in_scope().any(|c| head(&c.callee) == v && matches(spies.replaces, last(&c.callee))));
        if !replaced {
            return true;
        }
    }
    if uncalled(m.rest, m.name) {
        return true;
    }
    let kept: Vec<&str> = reach
        .whole
        .iter()
        .flat_map(|&(from, to)| kept_originals(text.get(from..to).unwrap_or(""), from, m.call, m.name))
        .collect();
    // The original is called from the stand-in, which runs where the mock is in force.
    calls
        .iter()
        .filter(|c| reach.whole.iter().any(|&(f, t)| f <= c.start && c.start < t))
        .any(|c| kept.contains(&c.callee.as_str()))
}

/// The method called on what precedes `after`: `mockReturnValue` in `).mockReturnValue(2)`.
fn method_after(after: &str) -> Option<&str> {
    let rest = after.trim_start().strip_prefix('.')?.trim_start();
    let end = rest.find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '$')).unwrap_or(rest.len());
    rest.get(..end).filter(|m| !m.is_empty())
}

/// The variable the expression starting at `start` is assigned to, on its own line.
fn bound_to(text: &str, start: usize) -> Option<&str> {
    let before = text.get(..start)?;
    let line = before.rsplit('\n').next().unwrap_or(before);
    let lhs = line.trim_end().strip_suffix('=')?;
    let var = lhs.trim_end().rsplit(|c: char| c.is_whitespace()).next()?;
    var.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '$').then_some(var).filter(|v| !v.is_empty())
}

/// Whether `text` holds `….name` not followed by a call: the function itself, kept.
fn uncalled(text: &str, name: &str) -> bool {
    let dotted = format!(".{name}");
    text.match_indices(&dotted).any(|(at, _)| {
        let after = text.get(at + dotted.len()..).unwrap_or("");
        let word = after.chars().next().is_some_and(|c| c.is_alphanumeric() || c == '_');
        !word && !after.trim_start().starts_with('(')
    })
}

/// The variables a scope assigns `….name` to, outside the mock call itself:
/// `real` in `real = orders.place`, both in `a, b = x.f, orders.place`.
fn kept_originals<'t>(body: &'t str, offset: usize, call: (usize, usize), name: &str) -> Vec<&'t str> {
    let mut out = Vec::new();
    let mut at = offset;
    for line in body.split('\n') {
        let (start, end) = (at, at + line.len());
        at = end + 1;
        if start < call.1 && call.0 < end {
            continue;
        }
        let Some((lhs, rhs)) = assignment(line) else { continue };
        if !uncalled(rhs, name) {
            continue;
        }
        for var in lhs.split(',') {
            let var = var.trim();
            let var = ["const ", "let ", "var "].iter().find_map(|k| var.strip_prefix(k)).unwrap_or(var).trim();
            if !var.is_empty() && var.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '$') {
                out.push(var);
            }
        }
    }
    out
}

/// A line's `lhs = rhs`, when its first `=` assigns rather than compares.
fn assignment(line: &str) -> Option<(&str, &str)> {
    let at = line.find('=')?;
    let before = line.get(..at)?;
    let after = line.get(at + 1..)?;
    let compares = after.starts_with('=') || before.ends_with(['!', '<', '>', '=']);
    (!compares && !before.contains('(')).then_some((before, after))
}
