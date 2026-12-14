//! Go. Five capabilities to begin with (#41): `functions`, `health`,
//! `modules`, `text` and `testing`; the rest are unset, and the checks that
//! need them skip Go files.
use tree_sitter::{Language, Node};

use super::{Caps, Pack};

mod classes;
mod dispatch;
mod functions;
mod gates;
mod gomod;
mod health;
mod modules;
mod testing;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_gates;
#[cfg(test)]
mod tests_gomod;
mod text;

pub static GO: Pack = Pack {
    id: "go",
    extensions: &[".go"],
    fences: &["go", "golang"],
    grammar,
    comment,
    caps: Caps {
        functions: functions::CAP,
        health: health::CAP,
        modules: modules::CAP,
        text: text::CAP,
        testing: testing::CAP,
        dispatch: dispatch::CAP,
        gates: gates::CAP,
        mutation: None,
        records: None,
        seams: None,
        styles: None,
        literals: None,
        classes: classes::CAP,
    },
};

fn comment(node: &Node) -> bool {
    node.kind() == "comment"
}

pub(super) fn grammar(ext: &str) -> Option<Language> {
    (ext == ".go").then(|| tree_sitter_go::LANGUAGE.into())
}
