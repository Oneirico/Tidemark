//! Python.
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
mod roots;
mod seams;
mod testing;
mod text;

pub static PYTHON: Pack = Pack {
    id: "python",
    extensions: &[".py", ".pyi"],
    fences: &["py", "python", "python3", "py3", "pycon", "pyi"],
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

/// A docstring is prose, not code: the string that opens a module, class or
/// function body.
fn comment(node: &Node) -> bool {
    node.kind() == "comment" || is_docstring(node)
}

fn is_docstring(node: &Node) -> bool {
    let Some(statement) = node.parent().filter(|p| p.kind() == "expression_statement") else { return false };
    let Some(holder) = statement.parent() else { return false };
    let opens = holder.named_child(0).is_some_and(|first| first.id() == statement.id());
    node.kind() == "string"
        && statement.named_child_count() == 1
        && opens
        && match holder.kind() {
            "module" => true,
            "block" => holder.parent().is_some_and(|d| matches!(d.kind(), "function_definition" | "class_definition")),
            _ => false,
        }
}

pub(super) fn grammar(ext: &str) -> Option<Language> {
    matches!(ext, ".py" | ".pyi").then(|| tree_sitter_python::LANGUAGE.into())
}
