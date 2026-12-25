//! The directives of Python's tools whose meaning depends on their operands or
//! on where the comment stands (#166): pylint, ty, bandit, semgrep, and the
//! file-wide ones of ruff, flake8, mypy and pyright. One a tool does not obey
//! (a `# ruff: noqa` after code) suppresses nothing, and is not counted.
use tree_sitter::Node;

use crate::lang::text::directive::{Part, after_word, alone, is_nosemgrep, own_line, parts};

/// `# ruff: noqa`, for every rule or for those it lists (`: F401`), on a line
/// of its own: ruff ignores one after code.
pub(super) fn is_ruff_file(node: &Node, text: &str) -> bool {
    let codes = |rest: &str| {
        let Some(list) = rest.trim_start().strip_prefix(':') else { return true };
        // A list without a code is refused, and suppresses nothing.
        let code = list.trim_start().trim_start_matches(|c: char| c.is_ascii_uppercase());
        code.len() < list.trim_start().len() && code.starts_with(|c: char| c.is_ascii_digit())
    };
    noqa_file(node, text, |p| p.strip_prefix("ruff")?.trim_start().strip_prefix(':'), codes)
}

/// `# flake8: noqa`, likewise: flake8 skips the file whatever follows it.
pub(super) fn is_flake8_file(node: &Node, text: &str) -> bool {
    noqa_file(node, text, |p| after_word(p, "flake8")?.trim_start().strip_prefix([':', '=']), |_| true)
}

fn noqa_file(node: &Node, text: &str, tool: fn(&str) -> Option<&str>, codes: fn(&str) -> bool) -> bool {
    own_line(node, text)
        && parts(node, text, "#").iter().any(|p| {
            let rest = tool(p.text).and_then(|r| after_word(r.trim_start(), "noqa"));
            rest.is_some_and(|r| codes(r) && (p.first || alone(r.trim_start())))
        })
}

/// `# mypy: ignore-errors`, which mypy reads at the start of a line only. Every
/// other option passes: most of them tighten.
pub(super) fn is_mypy_file(node: &Node, text: &str) -> bool {
    let options = text.get(node.byte_range()).and_then(|c| c.strip_prefix("# mypy: "));
    node.start_position().column == 0
        && options.is_some_and(|o| {
            o.split(',').any(|option| {
                let (name, value) = option.split_once('=').unwrap_or((option, "true"));
                name.trim().replace('-', "_") == "ignore_errors"
                    && matches!(value.trim().to_ascii_lowercase().as_str(), "true" | "yes" | "on" | "1")
            })
        })
}

/// `# pyright: basic`, or a rule switched off (`reportX=false`), in a list of
/// operands. `strict` wins over `basic`, but not over a rule switched off.
pub(super) fn is_pyright_file(node: &Node, text: &str) -> bool {
    let comment = text.get(node.byte_range()).unwrap_or_default().trim_start_matches('#').trim();
    let Some(list) = comment.strip_prefix("pyright:") else { return false };
    let operands: Vec<&str> = list.split(',').map(str::trim).collect();
    let off = |o: &&str| {
        let (rule, value) = o.split_once('=').unwrap_or((o, ""));
        rule.starts_with("report") && matches!(value.trim(), "false" | "none")
    };
    operands.iter().any(off) || (operands.contains(&"basic") && !operands.contains(&"strict"))
}

/// `# ty: ignore`, with rules or without, on the line it is about.
pub(super) fn is_ty_line(node: &Node, text: &str) -> bool {
    is_ty(node, text) && !heads_file(node, text)
}

/// The same before any code: ty then reads it for the whole file.
pub(super) fn is_ty_file(node: &Node, text: &str) -> bool {
    is_ty(node, text) && heads_file(node, text)
}

fn is_ty(node: &Node, text: &str) -> bool {
    let ignores = |p: &Part| {
        let rest = p.text.strip_prefix("ty")?.trim_start().strip_prefix(':')?;
        let rest = after_word(rest.trim_start(), "ignore")?;
        Some(match rest.trim_start().strip_prefix('[') {
            Some(rules) => rules.contains(']'),
            None => rest.is_empty() || (rest.starts_with(char::is_whitespace) && (p.first || alone(rest.trim_start()))),
        })
    };
    parts(node, text, "#").iter().any(|p| ignores(p) == Some(true))
}

/// Nothing but comments and blank lines before it, so it is on its own line too.
fn heads_file(node: &Node, text: &str) -> bool {
    let before = text.get(..node.start_byte()).unwrap_or_default().trim_start_matches('\u{feff}');
    before.lines().map(str::trim).all(|l| l.is_empty() || l.starts_with('#'))
}

fn at_module_level(node: &Node, text: &str) -> bool {
    own_line(node, text) && node.parent().is_some_and(|p| p.kind() == "module")
}

/// `# pylint: disable=…` for a line, a block or (`disable-next`) the next line.
pub(super) fn is_pylint_line(node: &Node, text: &str) -> bool {
    pylint(node, text) == Some(false)
}

/// `# pylint: skip-file`, `disable=all`, or a `disable` at module level, which
/// holds to the end of the file or to an `enable`.
pub(super) fn is_pylint_file(node: &Node, text: &str) -> bool {
    pylint(node, text) == Some(true)
}

/// Whether the comment is a pylint suppression, and if so of the whole file.
fn pylint(node: &Node, text: &str) -> Option<bool> {
    let found: Vec<bool> = parts(node, text, "#").iter().filter_map(|p| pragma(node, text, p)).collect();
    found.iter().copied().reduce(|a, b| a || b)
}

fn pragma(node: &Node, text: &str, part: &Part) -> Option<bool> {
    // Pylint reads its pragma after other words too (`# noqa pylint: disable=x`).
    let at = part.text.find("pylint:")?;
    let before = part.text.get(..at)?;
    if !before.is_empty() && !before.ends_with(char::is_whitespace) {
        return None;
    }
    let rest = part.text.get(at + "pylint:".len()..)?.trim_start();
    let end = rest.find(|c: char| !c.is_ascii_alphanumeric() && c != '-').unwrap_or(rest.len());
    let (action, rest) = rest.split_at_checked(end)?;
    // Up to a `;`, after which pylint reads a reason.
    let operands = rest.split(';').next().unwrap_or_default().trim();
    if matches!(action, "skip-file" | "disable-all") {
        return (before.is_empty() || operands.is_empty()).then_some(true);
    }
    let names: Vec<&str> = operands.strip_prefix('=')?.split(',').map(str::trim).collect();
    let named = names.first().is_some_and(|n| n.starts_with(|c: char| c.is_ascii_alphanumeric()));
    let listed = names.iter().all(|n| n.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')));
    if !named || !(before.is_empty() || listed) {
        return None;
    }
    match action {
        "disable" | "disable-msg" => Some(names.contains(&"all") || at_module_level(node, text)),
        "disable-next" => Some(false),
        _ => None,
    }
}

/// Bandit's `# nosec`, bare or with tests. Bandit reads it on a line of code:
/// after code any words are its reason, on a line of its own they are prose.
pub(super) fn is_nosec(node: &Node, text: &str) -> bool {
    let after_code = !own_line(node, text);
    parts(node, text, "#").iter().any(|p| {
        let rest = p.text.strip_prefix("nosec").and_then(|_| after_word(p.text, "nosec"));
        rest.is_some_and(|r| (p.first && after_code) || alone(r.trim_start_matches(':').trim_start()))
    })
}

pub(super) fn is_semgrep(node: &Node, text: &str) -> bool {
    is_nosemgrep(node, text, "#")
}
