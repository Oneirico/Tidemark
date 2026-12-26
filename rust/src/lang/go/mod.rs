//! Go (#41, #92, #134). Every capability but `styles`, which is for markup, and
//! what each leaves out is said in its file and ADR-0003 §8.
use tree_sitter::{Language, Node};

use super::{Caps, Pack};

mod classes;
mod dispatch;
mod functions;
mod gates;
mod gomod;
mod health;
mod literals;
mod mcp;
mod modules;
mod mutation;
mod records;
mod seams;
mod testing;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_gates;
#[cfg(test)]
mod tests_gomod;
#[cfg(test)]
mod tests_mutation;
#[cfg(test)]
mod tests_records;
#[cfg(test)]
mod tests_testing;
mod text;

pub static GO: Pack = Pack {
    id: "go",
    extensions: &[".go"],
    fences: &["go", "golang"],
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

fn comment(node: &Node) -> bool {
    node.kind() == "comment"
}

pub(super) fn grammar(ext: &str) -> Option<Language> {
    (ext == ".go").then(|| tree_sitter_go::LANGUAGE.into())
}
