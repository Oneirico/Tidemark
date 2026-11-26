//! The `dispatch` capability for Python (see ../dispatch.rs).
use tree_sitter::Node;

use crate::lang::dispatch::{Dispatch, Entry, Shape, dotted, is_constant, plain_string};
use crate::lang::text_of;

pub(in crate::lang) static CAP: Option<&Dispatch> = Some(&Dispatch {
    branches: BRANCHES,
    tables: Some("(dictionary) @table"),
    lookups: LOOKUPS,
    subject,
    tag,
    entries,
});

// `match` cases: one literal, or each member of `case "a" | "b":`.
const BRANCHES: &str = r#"
(comparison_operator (_) @subject operators: ["==" "!=" "is" "is not"] (_) @tag)
(comparison_operator (_) @tag operators: ["==" "!=" "is" "is not"] (_) @subject)
(comparison_operator (_) @subject operators: ["in" "not in"] [(tuple (_) @tag) (list (_) @tag) (set (_) @tag)])
(match_statement subject: (_) @subject body: (block (case_clause (case_pattern (_) @tag))))
(match_statement subject: (_) @subject body: (block (case_clause (case_pattern (union_pattern (_) @tag)))))
"#;

const LOOKUPS: &str = r#"
(subscript subscript: (_) @subject)
((call function: (attribute attribute: (identifier) @_m) arguments: (argument_list . (_) @subject))
 (#eq? @_m "get"))
"#;

fn subject(node: Node, text: &str) -> Option<String> {
    let name = dotted(node, text, &["identifier"], "attribute", "object", Some("attribute"))?;
    // The environment is `config-in-code`'s, not a vocabulary of the code's.
    (name != "os.environ" && !name.starts_with("os.environ.")).then_some(name)
}

fn tag(node: Node, text: &str) -> Option<String> {
    match node.kind() {
        // A raw or byte prefix leaves a word a word; an f-string is a template.
        "string" if !string_prefix(node, text).contains(['f', 'F']) => plain_string(node, text, "string_content"),
        // `Kind.A`, compared (`attribute`) or matched (`dotted_name`).
        "attribute" | "dotted_name" => Some(text_of(&node, text)).filter(|s| is_constant(s)).map(str::to_owned),
        _ => None,
    }
}

fn string_prefix<'s>(node: Node, text: &'s str) -> &'s str {
    node.named_child(0).filter(|s| s.kind() == "string_start").map_or("", |s| text_of(&s, text))
}

fn entries(node: Node, text: &str) -> Vec<Entry> {
    let mut cursor = node.walk();
    let pairs: Vec<Node> = node.named_children(&mut cursor).filter(|c| c.kind() == "pair").collect();
    pairs
        .into_iter()
        .filter_map(|pair| {
            let key = pair.child_by_field_name("key").filter(|k| k.kind() == "string")?;
            let name = plain_string(key, text, "string_content")?;
            Some((name, pair.child_by_field_name("value").and_then(|v| shape(v, text))))
        })
        .collect()
}

fn shape(value: Node, text: &str) -> Option<Shape> {
    Some(match value.kind() {
        "string" | "concatenated_string" => Shape::String,
        "integer" | "float" => Shape::Number,
        "unary_operator" if matches!(value.child_by_field_name("argument")?.kind(), "integer" | "float") => {
            Shape::Number
        }
        "call" if text_of(&value.child_by_field_name("function")?, text) == "re.compile" => Shape::Regex,
        "list" | "tuple" => Shape::Array,
        "dictionary" => Shape::Object,
        "lambda" => Shape::Function,
        "true" | "false" | "none" => Shape::Bool,
        _ => return None,
    })
}
