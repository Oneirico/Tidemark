//! `@path` imports: Claude Code's (and Gemini CLI's) way for an instruction
//! file to pull another in, resolved from the importing file's folder.

/// One import: as written after the `@`, the path it names from the root,
/// and its line.
pub struct Import {
    pub written: String,
    pub path: String,
    pub line: u32,
}

/// Whether `rel` is read as a document: Markdown, Cursor's `.mdc`, or a file
/// with no extension (`.cursorrules`). A script a skill bundles is not.
pub fn is_document(rel: &str) -> bool {
    let name = rel.rsplit('/').next().unwrap_or(rel).to_ascii_lowercase();
    let bare = !name.trim_start_matches('.').contains('.');
    bare || name.ends_with(".md") || name.ends_with(".mdc") || name.ends_with(".markdown")
}

/// The imports in `text`'s prose, the file at `rel` importing them.
pub fn of(rel: &str, text: &str) -> Vec<Import> {
    let dir = rel.rsplit_once('/').map_or("", |(dir, _)| dir);
    let mut out = Vec::new();
    for (line, prose) in super::prose(text) {
        for word in words(&prose) {
            if let Some(path) = resolve(dir, word) {
                out.push(Import { written: word.to_owned(), path, line });
            }
        }
    }
    out
}

/// What follows each `@` that starts a word: not an email's (`a@b.com`).
fn words(line: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut before = ' ';
    for (at, c) in line.char_indices() {
        if c == '@' && (before.is_whitespace() || matches!(before, '(' | '[' | '"' | '\'')) {
            let rest = line.get(at + 1..).unwrap_or_default();
            let end =
                rest.find(|c: char| c.is_whitespace() || matches!(c, ')' | ']' | '"' | '\'' | ',' | ';' | '<' | '>'));
            let word = rest.get(..end.unwrap_or(rest.len())).unwrap_or_default();
            out.push(word.trim_end_matches(['.', ':', '!', '?']));
        }
        before = c;
    }
    out
}

/// The path `word` names from the root, when it is a file's: its last part
/// has an extension (`@AGENTS.md`, `@docs/git.md`). A mention (`@team`), a
/// scope (`@types/node`), a version (`@1.2.3`), a home or absolute path, a
/// URL and a variable are not the tree's.
fn resolve(dir: &str, word: &str) -> Option<String> {
    if word.is_empty() || word.starts_with(['~', '/', '$', '{']) || word.contains([':', '@', '*', '?', '\\']) {
        return None;
    }
    if !is_file_name(word.rsplit('/').next()?) {
        return None;
    }
    let mut parts: Vec<&str> = Vec::new();
    for part in dir.split('/').chain(word.split('/')) {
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

/// A name with an extension that starts with a letter: `x.md`, `.env.example`;
/// not `1.2.3` or `v1.2`.
fn is_file_name(name: &str) -> bool {
    let Some((stem, ext)) = name.rsplit_once('.') else { return false };
    let extension = ext.len() <= 10 && ext.starts_with(|c: char| c.is_ascii_alphabetic());
    extension && ext.chars().all(|c| c.is_ascii_alphanumeric()) && (!stem.is_empty() || name.starts_with('.'))
}
