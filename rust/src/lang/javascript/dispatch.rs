//! The `dispatch` capability for JavaScript and TypeScript (see ../dispatch.rs).
use tree_sitter::Node;

use crate::lang::dispatch::{Dispatch, Entry, Shape, dotted, is_constant, is_tag, plain_string};
use crate::lang::text_of;

pub(in crate::lang) static CAP: Option<&Dispatch> = Some(&Dispatch {
    branches: BRANCHES,
    tables: Some("(object) @table"),
    lookups: LOOKUPS,
    subject,
    tag,
    entries,
    exhaustive: Some(super::exhaustive::exhaustive),
});

const BRANCHES: &str = r#"
(binary_expression left: (_) @subject operator: ["===" "==" "!==" "!="] right: (_) @tag)
(binary_expression left: (_) @tag operator: ["===" "==" "!==" "!="] right: (_) @subject)
(switch_statement value: (parenthesized_expression (_) @subject) body: (switch_body (switch_case value: (_) @tag)))
((call_expression
   function: (member_expression object: (array (_) @tag) property: (property_identifier) @_m)
   arguments: (arguments . (_) @subject .))
 (#eq? @_m "includes"))
"#;

const LOOKUPS: &str = r#"
(subscript_expression index: (_) @subject)
((call_expression
   function: (member_expression property: (property_identifier) @_m)
   arguments: (arguments . (_) @subject .))
 (#eq? @_m "get"))
"#;

fn subject(node: Node, text: &str) -> Option<String> {
    let name = dotted(node, text, &["identifier", "this"], "member_expression", "object", Some("property"))?;
    // The environment is `config-in-code`'s, not a vocabulary of the code's.
    // `import.meta.env` is no name here: `import.meta` is not an identifier.
    (name != "process.env" && !name.starts_with("process.env.")).then_some(name)
}

fn tag(node: Node, text: &str) -> Option<String> {
    match node.kind() {
        "string" | "template_string" => plain_string(node, text, "string_fragment"),
        // `SyntaxKind.Identifier`: an enum member is a tag as much as a string is.
        "member_expression" => Some(text_of(&node, text)).filter(|s| is_constant(s)).map(str::to_owned),
        _ => None,
    }
}

fn entries(node: Node, text: &str) -> Vec<Entry> {
    let mut cursor = node.walk();
    let children: Vec<Node> = node.named_children(&mut cursor).collect();
    children
        .into_iter()
        .filter_map(|entry| match entry.kind() {
            "pair" => {
                let key = entry.child_by_field_name("key")?;
                let name = match key.kind() {
                    "property_identifier" => Some(text_of(&key, text).to_owned()).filter(|k| is_tag(k)),
                    "string" => plain_string(key, text, "string_fragment"),
                    _ => None,
                }?;
                Some(Entry::of(name, entry.child_by_field_name("value"), text, shape))
            }
            // `{ copy() {…} }` maps a member to a handler as `copy: () => …` does.
            "method_definition" => {
                let key = entry.child_by_field_name("name").filter(|k| k.kind() == "property_identifier")?;
                Some(Entry { key: text_of(&key, text).to_owned(), shape: Some(Shape::Function), value: None })
            }
            _ => None,
        })
        .collect()
}

fn shape(value: Node, text: &str) -> Option<Shape> {
    Some(match value.kind() {
        "string" | "template_string" => Shape::String,
        "number" => Shape::Number,
        "unary_expression" if value.child_by_field_name("argument")?.kind() == "number" => Shape::Number,
        "regex" => Shape::Regex,
        "new_expression" if text_of(&value.child_by_field_name("constructor")?, text) == "RegExp" => Shape::Regex,
        "array" => Shape::Array,
        "object" => Shape::Object,
        "arrow_function" | "function_expression" | "generator_function" => Shape::Function,
        "true" | "false" | "null" => Shape::Bool,
        _ => return None,
    })
}
