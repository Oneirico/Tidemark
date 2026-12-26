//! JavaScript and TypeScript: one pack, three grammars. TypeScript is not a
//! superset at the grammar level (`<T>(x) => x` is a cast in `.ts`, JSX in
//! `.tsx`), so the extension, not the content, picks the grammar. Of a
//! component file (`.astro`, `.svelte`, `.vue`) it reads the scripts, in the
//! dialect they say they are in (../component.rs).
use tree_sitter::{Language, Node};

use super::{Caps, Pack};

mod classes;
mod dispatch;
mod exhaustive;
mod functions;
mod gates;
mod health;
mod literals;
mod mcp;
mod modules;
mod mutation;
mod packages;
mod records;
mod routes;
mod seams;
mod sheets;
mod styles;
mod testing;
mod text;
mod tsconfig;
mod workspace;

pub static JAVASCRIPT: Pack = Pack {
    id: "javascript",
    extensions: &[".ts", ".tsx", ".js", ".jsx", ".mjs", ".cjs", ".mts", ".cts", ".astro", ".svelte", ".vue"],
    fences: &["js", "javascript", "ts", "typescript", "jsx", "tsx", "mjs", "cjs"],
    grammar,
    comment,
    prepare: super::as_written,
    caps: Caps {
        functions: functions::CAP,
        health: health::CAP,
        modules: modules::CAP,
        text: text::CAP,
        testing: testing::CAP,
        dispatch: dispatch::CAP,
        gates: gates::CAP,
        mutation: mutation::CAP,
        records: records::CAP,
        seams: seams::CAP,
        styles: styles::CAP,
        literals: literals::CAP,
        classes: classes::CAP,
        mcp: mcp::CAP,
        routes: routes::CAP,
    },
};

/// A `#!` line is not a comment to the grammar, but it is not code either.
fn comment(node: &Node) -> bool {
    matches!(node.kind(), "comment" | "html_comment" | "hash_bang_line")
}

pub(super) fn grammar(ext: &str) -> Option<Language> {
    match ext {
        // A component's scripts are parsed in the dialect they are in; this is
        // the grammar of its extension, before there is a text to ask.
        ".ts" | ".mts" | ".cts" | ".astro" | ".svelte" | ".vue" => {
            Some(tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into())
        }
        ".tsx" => Some(tree_sitter_typescript::LANGUAGE_TSX.into()),
        ".js" | ".jsx" | ".mjs" | ".cjs" => Some(tree_sitter_javascript::LANGUAGE.into()),
        _ => None,
    }
}
