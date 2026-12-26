//! Shell: Bash and POSIX sh, and bats tests, read with the Bash grammar.
use tree_sitter::{Language, Node};

use super::{Caps, Pack};

mod bats;
mod dispatch;
mod functions;
mod gates;
mod health;
mod modules;
mod mutation;
mod seams;
mod testing;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_caps;
#[cfg(test)]
mod tests_trees;
mod text;

pub static BASH: Pack = Pack {
    id: "shell",
    extensions: &[".sh", ".bash", ".bats"],
    fences: &["sh", "bash", "shell", "zsh", "console", "shell-session", "shellsession"],
    grammar,
    comment,
    prepare: bats::prepare,
    caps: Caps {
        functions: functions::CAP,
        health: health::CAP,
        modules: modules::CAP,
        text: text::CAP,
        testing: testing::CAP,
        dispatch: dispatch::CAP,
        gates: gates::CAP,
        mutation: mutation::CAP,
        records: None,
        seams: seams::CAP,
        styles: None,
        literals: None,
        classes: None,
        mcp: None,
        routes: None,
    },
};

fn comment(node: &Node) -> bool {
    node.kind() == "comment"
}

pub(super) fn grammar(ext: &str) -> Option<Language> {
    matches!(ext, ".sh" | ".bash" | ".bats").then(|| tree_sitter_bash::LANGUAGE.into())
}
