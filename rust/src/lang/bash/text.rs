//! The `text` capability for this pack (see ../text.rs). Every `$NAME` is a
//! variable, from the environment or not, so Bash names no environment reads;
//! a default (`${NAME:-value}`) is still a fallback a deploy can forget.
use tree_sitter::Node;

use crate::lang::text::{Hatch, Level, Pair, Site, Text, inside};

pub(in crate::lang) static CAP: Option<&Text> = Some(&Text {
    comments: "(comment) @comment",
    hatches: HATCHES,
    env_reads: None,
    env_defaults: Some(ENV_DEFAULTS),
    literal,
    assignment,
    comparison,
    handler: None,
    in_test: None,
});

static HATCHES: &[Hatch] = &[Hatch {
    kind: "shellcheck-disable",
    level: Level::Low,
    what: "a shellcheck rule is suppressed",
    site: Site::Comment(r"#\s*shellcheck\s+disable="),
}];

// `-` and `:-` substitute the value; `:=`, `:?`, `#`, `%` and `/` do something else.
const ENV_DEFAULTS: &str = r#"
(expansion
  (variable_name) @name
  ["-" ":-"]
  [(word) (string) (raw_string)] @value)
"#;

fn literal(node: &Node, _text: &str) -> Option<(usize, usize)> {
    matches!(node.kind(), "string" | "raw_string").then(|| inside(node, 1, 1)).flatten()
}

fn assignment<'t>(node: &Node<'t>, _text: &str) -> Option<Pair<'t>> {
    if node.kind() != "variable_assignment" {
        return None;
    }
    Some((node.child_by_field_name("name")?, node.child_by_field_name("value")?))
}

fn comparison<'t>(node: &Node<'t>, text: &str) -> Option<Pair<'t>> {
    if node.kind() != "binary_expression" {
        return None;
    }
    let op = node.child_by_field_name("operator")?;
    matches!(text.get(op.byte_range()), Some("=" | "==" | "!="))
        .then(|| Some((node.child_by_field_name("left")?, node.child_by_field_name("right")?)))
        .flatten()
}
