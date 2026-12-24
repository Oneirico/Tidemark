//! The `dispatch` capability for Julia (see ../dispatch.rs). Julia's own
//! answer to tag dispatch is multiple dispatch on types; a chain of
//! `x == :a` / `x === "b"` is what it replaces.
use tree_sitter::Node;

use crate::lang::dispatch::{Dispatch, Entry, Shape, dotted, is_tag, plain_string};
use crate::lang::functions::last_named;
use crate::lang::text_of;

pub(in crate::lang) static CAP: Option<&Dispatch> = Some(&Dispatch {
    branches: BRANCHES,
    tables: Some(TABLES),
    lookups: LOOKUPS,
    subject,
    tag,
    entries,
    exhaustive: None,
});

const BRANCHES: &str = r#"
((binary_expression (_) @subject . (operator) @_op . (_) @tag) (#any-of? @_op "==" "===" "!=" "!=="))
((binary_expression (_) @tag . (operator) @_op . (_) @subject) (#any-of? @_op "==" "===" "!=" "!=="))
"#;

// `Dict(:a => 1, :b => 2)`: a table keyed by symbols.
const TABLES: &str = r#"((call_expression (identifier) @_f (argument_list)) @table (#eq? @_f "Dict"))"#;

const LOOKUPS: &str = r#"
(index_expression (_) (vector_expression . (_) @subject .))
((call_expression (identifier) @_f (argument_list . (_) . (_) @subject)) (#eq? @_f "get"))
"#;

fn subject(node: Node, text: &str) -> Option<String> {
    let name = dotted(node, text, &["identifier"], "field_expression", "value", None)?;
    // The environment is `config-in-code`'s, not a vocabulary of the code's.
    (name != "ENV" && !name.starts_with("ENV.")).then_some(name)
}

fn tag(node: Node, text: &str) -> Option<String> {
    match node.kind() {
        // `:table`: a symbol is Julia's tag.
        "quote_expression" => {
            let name = node.named_child(0).filter(|n| n.kind() == "identifier" && node.named_child_count() == 1)?;
            Some(text_of(&name, text).to_owned()).filter(|s| is_tag(s))
        }
        "string_literal" => plain_string(node, text, "content"),
        _ => None,
    }
}

fn entries(node: Node, text: &str) -> Vec<Entry> {
    let Some(args) = node.named_child(1) else { return Vec::new() };
    let mut cursor = args.walk();
    let pairs: Vec<Node> = args.named_children(&mut cursor).filter(|c| c.kind() == "binary_expression").collect();
    pairs
        .into_iter()
        .filter_map(|pair| {
            pair.named_child(1).filter(|o| o.kind() == "operator" && text_of(o, text) == "=>")?;
            let name = tag(pair.named_child(0)?, text)?;
            Some(Entry::of(name, pair.named_child(2), text, shape))
        })
        .collect()
}

fn shape(value: Node, text: &str) -> Option<Shape> {
    Some(match value.kind() {
        "string_literal" => Shape::String,
        "integer_literal" | "float_literal" => Shape::Number,
        "unary_expression" if matches!(last_named(&value)?.kind(), "integer_literal" | "float_literal") => {
            Shape::Number
        }
        "prefixed_string_literal" if text_of(&value, text).starts_with('r') => Shape::Regex,
        "vector_expression" | "tuple_expression" => Shape::Array,
        "arrow_function_expression" => Shape::Function,
        "boolean_literal" => Shape::Bool,
        "identifier" if text_of(&value, text) == "nothing" => Shape::Bool,
        "call_expression" if value.named_child(0).is_some_and(|f| text_of(&f, text) == "Dict") => Shape::Object,
        _ => return None,
    })
}
