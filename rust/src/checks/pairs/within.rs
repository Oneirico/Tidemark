//! A side's `within`: the names a registry declares are the keys of one block,
//! not every line that looks like a key. A YAML catalogue's `verbs.handlers`,
//! a Python dict literal, a JavaScript object: each is a line that opens a
//! block and the lines indented under it. Indentation is read, not a grammar,
//! so a YAML file, a dict and an object are read alike without a parser.
use regex::Regex;

/// A line's 1-based number and its text.
pub(super) type Line<'t> = (u32, &'t str);

/// The lines names are read from. With no `within`, every line. Otherwise the
/// first line matching the first pattern opens a block; the next pattern is
/// looked for among that block's direct children, and so on; the last block's
/// direct children are returned. A pattern that matches nothing: no lines.
pub(super) fn lines<'t>(text: &'t str, within: &[Regex]) -> Vec<Line<'t>> {
    let all: Vec<Line<'t>> =
        text.lines().enumerate().map(|(i, l)| (u32::try_from(i + 1).unwrap_or(u32::MAX), l)).collect();
    let mut candidates: Vec<usize> = (0..all.len()).collect();
    for pattern in within {
        let Some(&opener) = candidates.iter().find(|&&i| all.get(i).is_some_and(|(_, l)| pattern.is_match(l))) else {
            return Vec::new();
        };
        candidates = children(&all, opener);
    }
    candidates.into_iter().filter_map(|i| all.get(i).copied()).collect()
}

/// The indices of the lines directly under `opener`: those of the block's
/// shallowest indentation. The block ends at the first line indented no deeper
/// than the opener (`}` closing a dict ends it); blank and comment lines
/// neither end it nor count as children.
fn children(all: &[Line], opener: usize) -> Vec<usize> {
    let Some(depth) = all.get(opener).map(|(_, l)| indent(l)) else {
        return Vec::new();
    };
    let mut child_depth = None;
    let mut out = Vec::new();
    for (i, (_, line)) in all.iter().enumerate().skip(opener + 1) {
        if quiet(line) {
            continue;
        }
        let at = indent(line);
        if at <= depth {
            break;
        }
        if *child_depth.get_or_insert(at) == at {
            out.push(i);
        }
    }
    out
}

fn indent(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// A blank line, or a comment in YAML, Python, shell or a C-like language.
fn quiet(line: &str) -> bool {
    let t = line.trim_start();
    t.is_empty() || t.starts_with('#') || t.starts_with("//")
}
