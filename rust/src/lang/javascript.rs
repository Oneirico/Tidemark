//! JavaScript and TypeScript: one pack, three grammars. TypeScript is not a
//! superset at the grammar level (`<T>(x) => x` is a cast in `.ts`, JSX in
//! `.tsx`), so the extension, not the content, picks the grammar.
use tree_sitter::Language;

/// What the grammars emit for text that is not code. A `#!` line is not a
/// comment to the grammar, but it is not code either, so it is blanked too.
pub(super) const COMMENT_KINDS: &[&str] = &["comment", "html_comment", "hash_bang_line"];

pub(super) fn grammar(ext: &str) -> Option<Language> {
    match ext {
        ".ts" | ".mts" | ".cts" => Some(tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into()),
        ".tsx" => Some(tree_sitter_typescript::LANGUAGE_TSX.into()),
        ".js" | ".jsx" | ".mjs" | ".cjs" => Some(tree_sitter_javascript::LANGUAGE.into()),
        _ => None,
    }
}
