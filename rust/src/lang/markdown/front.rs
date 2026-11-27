//! Front matter, and `**Key:** value` lines: where a document states its
//! status, date or owner. Neither is YAML; both are what such a field looks like.
use super::{Block, Field, FrontMatter, Lines};

fn line_no(index: usize) -> u32 {
    u32::try_from(index.saturating_add(1)).unwrap_or(u32::MAX)
}

/// Front matter at the top of `lines`, and how many lines it takes. A `---` on
/// the first line that nothing closes is a thematic break, not front matter.
pub(super) fn split(lines: &[&str]) -> Option<(FrontMatter, usize)> {
    if lines.first()?.trim_end() != "---" {
        return None;
    }
    let close = lines.iter().skip(1).position(|l| matches!(l.trim_end(), "---" | "..."))? + 1;
    let mut fields: Vec<Field> = Vec::new();
    for (i, line) in lines.get(1..close).unwrap_or_default().iter().enumerate() {
        let at = line_no(i + 1);
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        // An indented line or a `- item` belongs to the key above it.
        if line.starts_with([' ', '\t', '-']) {
            if let Some(last) = fields.last_mut() {
                if !last.value.is_empty() {
                    last.value.push('\n');
                }
                last.value.push_str(line.trim());
            }
            continue;
        }
        if let Some((key, value)) = line.split_once(':') {
            let key = key.trim();
            if !key.is_empty() {
                fields.push(Field { key: key.to_owned(), value: unquote(value.trim()).to_owned(), line: at });
            }
        }
    }
    let lines_used = Lines { start: 1, end: line_no(close) };
    Some((FrontMatter { lines: lines_used, fields }, close + 1))
}

fn unquote(value: &str) -> &str {
    for q in ['"', '\''] {
        if let Some(inner) = value.strip_prefix(q).and_then(|v| v.strip_suffix(q)) {
            return inner;
        }
    }
    value
}

/// The `**Key:** value` (or `**Key**: value`, or with `__`) lines of a block.
pub(super) fn labels(block: &Block) -> Vec<Field> {
    let mut out = Vec::new();
    for (i, line) in block.text.split('\n').enumerate() {
        if let Some((key, value)) = label(line) {
            let at = block.lines.start.saturating_add(u32::try_from(i).unwrap_or(u32::MAX));
            out.push(Field { key, value, line: at });
        }
    }
    out
}

fn label(line: &str) -> Option<(String, String)> {
    let line = line.trim();
    for mark in ["**", "__"] {
        let Some(inside) = line.strip_prefix(mark) else { continue };
        let (name, rest) = inside.split_once(mark)?;
        let (key, value) = match name.strip_suffix(':') {
            Some(key) => (key, rest),
            None => (name, rest.strip_prefix(':')?),
        };
        let key = key.trim();
        // A long bold opening is emphasis, not a field's name.
        if key.is_empty() || key.chars().count() > 40 || key.contains('*') {
            return None;
        }
        return Some((key.to_owned(), value.trim().to_owned()));
    }
    None
}
