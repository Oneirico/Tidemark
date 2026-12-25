//! Julia.
use tree_sitter::{Language, Node};

use super::{Caps, Pack};

mod classes;
mod dispatch;
mod functions;
mod gates;
mod health;
mod modules;
mod mutation;
mod packages;
mod project;
mod records;
mod seams;
mod testing;
#[cfg(test)]
mod tests;
mod text;

pub static JULIA: Pack = Pack {
    id: "julia",
    extensions: &[".jl"],
    fences: &["jl", "julia", "jldoctest"],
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
        literals: None,
        classes: classes::CAP,
        mcp: None,
        routes: None,
    },
};

fn comment(node: &Node) -> bool {
    matches!(node.kind(), "line_comment" | "block_comment")
}

pub(super) fn grammar(ext: &str) -> Option<Language> {
    (ext == ".jl").then(|| tree_sitter_julia::LANGUAGE.into())
}
