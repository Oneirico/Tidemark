//! The `literals` capability for Rust (see ../literals.rs). Strings only: Rust
//! has no object literal a payload is written as, short of a macro's tokens.
use tree_sitter::{Node, Tree};

use super::text::{in_test, literal};
use crate::lang::literals::{Found, Literals, Seen, Value, walk};
use crate::lang::text::{LOG_LEVELS, is_log};
use crate::lang::text_of;

pub(in crate::lang) static CAP: Option<&Literals> = Some(&Literals { found });

/// Macros whose strings are a message to format or print, or a file to read:
/// never a value a rule owns.
const FORMATS: &[&str] = &[
    "format",
    "format_args",
    "write",
    "writeln",
    "print",
    "println",
    "eprint",
    "eprintln",
    "panic",
    "assert",
    "assert_eq",
    "assert_ne",
    "debug_assert",
    "debug_assert_eq",
    "debug_assert_ne",
    "unreachable",
    "todo",
    "unimplemented",
    "concat",
    "include",
    "include_str",
    "include_bytes",
    "env",
    "option_env",
    "compile_error",
];

fn found(tree: &Tree, text: &str) -> Vec<Found> {
    walk(tree, text, judge)
}

fn judge(node: Node, text: &str) -> Seen {
    match node.kind() {
        "string_literal" | "raw_string_literal" => string(&node, text).map_or(Seen::Skip, Seen::Literal),
        // An attribute's strings configure the compiler or a derive.
        "attribute_item" | "inner_attribute_item" | "use_declaration" | "extern_crate_declaration" => Seen::Skip,
        "macro_invocation" if formats(&node, text) => Seen::Skip,
        "source_file" | "mod_item" | "function_item" | "impl_item" if in_test(&node, text) => Seen::Skip,
        _ => Seen::Enter,
    }
}

fn formats(node: &Node, text: &str) -> bool {
    let name = node.child_by_field_name("macro").map_or("", |m| text_of(&m, text));
    let last = name.rsplit("::").next().unwrap_or(name);
    FORMATS.contains(&last) || LOG_LEVELS.contains(&last) || is_log(name)
}

/// A string's contents; none for one a macro formats (`bail!("no {id}")`).
fn string(node: &Node, text: &str) -> Option<Value> {
    let (from, to) = literal(node, text)?;
    let contents = text.get(from..to)?;
    let in_macro = node.parent().is_some_and(|p| p.kind() == "token_tree");
    let placeholder = contents.replace("{{", "").contains('{');
    (!(in_macro && placeholder)).then(|| Value::Text(contents.to_owned()))
}
