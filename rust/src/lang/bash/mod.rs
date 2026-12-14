//! Shell: Bash and POSIX sh, read with the Bash grammar.
use tree_sitter::{Language, Node};

use super::{Caps, Pack};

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
mod text;

pub static BASH: Pack = Pack {
    id: "shell",
    extensions: &[".sh", ".bash"],
    fences: &["sh", "bash", "shell", "zsh", "console", "shell-session", "shellsession"],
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
        mutation: mutation::CAP,
        records: None,
        seams: seams::CAP,
        styles: None,
        literals: None,
        classes: None,
        mcp: None,
    },
};

fn comment(node: &Node) -> bool {
    node.kind() == "comment"
}

pub(super) fn grammar(ext: &str) -> Option<Language> {
    matches!(ext, ".sh" | ".bash").then(|| tree_sitter_bash::LANGUAGE.into())
}
