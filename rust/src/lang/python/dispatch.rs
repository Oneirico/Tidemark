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
    exhaustive: Some(exhaustive),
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
            Some(Entry::of(name, pair.child_by_field_name("value"), text, shape))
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

/// Whether the `match` or `if … elif` ladder `node` is a tag of ends by
/// handing its subject to `assert_never`: a type checker refuses that once a
/// tag has no branch, and the call raises when it is reached. A `Literal` or
/// an `Enum` alone does neither, nor does a `dict[Kind, …]`.
fn exhaustive(node: Node, text: &str) -> bool {
    let mut at = node.parent();
    while let Some(n) = at {
        match n.kind() {
            "case_pattern"
            | "union_pattern"
            | "case_clause"
            | "comparison_operator"
            | "boolean_operator"
            | "parenthesized_expression"
            | "elif_clause"
            | "tuple"
            | "list"
            | "set" => at = n.parent(),
            // The cases' block; any other is a branch's body, not its test.
            "block" => at = n.parent().filter(|p| p.kind() == "match_statement"),
            "match_statement" => return match_ends_in_never(n, text),
            "if_statement" => {
                let mut cursor = n.walk();
                let last = n.children_by_field_name("alternative", &mut cursor).last();
                return last
                    .filter(|e| e.kind() == "else_clause")
                    .and_then(|e| e.child_by_field_name("body"))
                    .is_some_and(|b| asserts_never(b, text));
            }
            _ => return false,
        }
    }
    false
}

fn match_ends_in_never(node: Node, text: &str) -> bool {
    let Some(body) = node.child_by_field_name("body") else { return false };
    let mut cursor = body.walk();
    let last = body.named_children(&mut cursor).filter(|c| c.kind() == "case_clause").last();
    last.and_then(|c| c.child_by_field_name("consequence")).is_some_and(|b| asserts_never(b, text))
}

/// Whether a statement of `block` is `assert_never(name)`, returned or not,
/// `typing.` before it or not.
fn asserts_never(block: Node, text: &str) -> bool {
    let mut cursor = block.walk();
    block
        .named_children(&mut cursor)
        .filter_map(|statement| statement.named_child(0).filter(|c| c.kind() == "call"))
        .filter_map(|call| call.child_by_field_name("function"))
        .any(|f| text_of(&f, text).rsplit('.').next() == Some("assert_never"))
}
