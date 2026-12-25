//! Rust.
use tree_sitter::{Language, Node};

use super::{Caps, Pack};

mod classes;
mod dispatch;
mod functions;
mod gates;
mod health;
mod literals;
mod mcp;
mod modules;
mod mutation;
mod packages;
mod records;
mod seams;
mod testing;
mod text;

#[cfg(test)]
mod tests;

pub static RUST: Pack = Pack {
    id: "rust",
    extensions: &[".rs"],
    fences: &["rs", "rust"],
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
        styles: None,
        literals: literals::CAP,
        classes: classes::CAP,
        mcp: mcp::CAP,
        routes: None,
    },
};

/// Doc comments too: `///` and `//!` are prose, not code.
fn comment(node: &Node) -> bool {
    matches!(node.kind(), "line_comment" | "block_comment")
}

pub(super) fn grammar(ext: &str) -> Option<Language> {
    (ext == ".rs").then(|| tree_sitter_rust::LANGUAGE.into())
}
