//! The `text` capability for this pack (see ../text.rs).
use tree_sitter::Node;

use crate::lang::text::{Fault, Handler, Hatch, Level, Pair, Site, Text, inside, key_of, statements};

pub(in crate::lang) static CAP: Option<&Text> = Some(&Text {
    comments: "(comment) @comment",
    hatches: HATCHES,
    env_reads: Some(ENV_READS),
    env_defaults: Some(ENV_DEFAULTS),
    literal,
    assignment,
    comparison,
    handler: Some(handler),
});

static HATCHES: &[Hatch] = &[
    Hatch {
        kind: "eslint-disable-file",
        level: Level::Medium,
        what: "`eslint-disable` without `-next-line` switches rules off for the rest of the file",
        // The closing `(\s|\*/)` is what keeps `eslint-disable-line` out.
        site: Site::Comment(r"/\*\s*eslint-disable(?:\s|\*/)"),
    },
    Hatch {
        kind: "eslint-disable",
        level: Level::Low,
        what: "`eslint-disable-line` suppresses a lint rule",
        site: Site::Comment(r"eslint-disable-(?:next-)?line"),
    },
    Hatch {
        kind: "ts-nocheck",
        level: Level::High,
        what: "`@ts-nocheck` turns the type checker off for the file",
        site: Site::Comment(r"@ts-nocheck"),
    },
    Hatch {
        kind: "ts-ignore",
        level: Level::Medium,
        what: "`@ts-ignore` silences a type error, and keeps silencing it after it is fixed",
        site: Site::Comment(r"@ts-ignore"),
    },
    Hatch {
        kind: "ts-expect-error",
        level: Level::Low,
        what: "`@ts-expect-error` suppresses a type error",
        site: Site::Comment(r"@ts-expect-error"),
    },
    Hatch { kind: "any", level: Level::Low, what: "`any` opts out of the type system", site: Site::Node(is_any) },
    Hatch { kind: "test-skip", level: Level::Low, what: "a test is skipped", site: Site::Query(TEST_SKIP) },
    Hatch {
        kind: "test-only",
        level: Level::High,
        what: "`.only` silently skips every other test in the file",
        site: Site::Query(TEST_ONLY),
    },
    Hatch {
        kind: "no-cover",
        level: Level::Low,
        what: "code hidden from coverage",
        site: Site::Comment(r"(?:istanbul|c8|v8)\s+ignore"),
    },
];

/// `any` is a type only TypeScript's grammars have a node for.
fn is_any(node: &Node, text: &str) -> bool {
    node.kind() == "predefined_type" && text.get(node.byte_range()) == Some("any")
}

const TEST_SKIP: &str = r#"
(call_expression
  function: (member_expression object: (identifier) @_o property: (property_identifier) @_p) @hatch
  (#match? @_o "^(it|test|describe)$") (#eq? @_p "skip"))
(call_expression function: (identifier) @hatch (#match? @hatch "^(xit|xdescribe|xtest)$"))
(pair key: (property_identifier) @_k value: (true) (#eq? @_k "skip")) @hatch
"#;

const TEST_ONLY: &str = r#"
(call_expression
  function: (member_expression object: (identifier) @_o property: (property_identifier) @_p) @hatch
  (#match? @_o "^(it|test|describe)$") (#eq? @_p "only"))
"#;

const ENV_READS: &str = r#"
(member_expression
  object: (member_expression object: (identifier) @_o property: (property_identifier) @_e)
  property: (property_identifier) @name
  (#eq? @_o "process") (#eq? @_e "env"))
(subscript_expression
  object: (member_expression object: (identifier) @_o property: (property_identifier) @_e)
  index: (string (string_fragment) @name)
  (#eq? @_o "process") (#eq? @_e "env"))
(member_expression
  object: (member_expression object: (meta_property) property: (property_identifier) @_e)
  property: (property_identifier) @name
  (#eq? @_e "env"))
(variable_declarator
  name: (object_pattern (shorthand_property_identifier_pattern) @name)
  value: (member_expression object: (identifier) @_o property: (property_identifier) @_e)
  (#eq? @_o "process") (#eq? @_e "env"))
"#;

const ENV_DEFAULTS: &str = r#"
(binary_expression
  left: (member_expression
    object: (member_expression object: (identifier) @_o property: (property_identifier) @_e)
    property: (property_identifier) @name)
  operator: ["??" "||"]
  right: [(string) (template_string)] @value
  (#eq? @_o "process") (#eq? @_e "env"))
(binary_expression
  left: (subscript_expression
    object: (member_expression object: (identifier) @_o property: (property_identifier) @_e)
    index: (string (string_fragment) @name))
  operator: ["??" "||"]
  right: [(string) (template_string)] @value
  (#eq? @_o "process") (#eq? @_e "env"))
"#;

fn literal(node: &Node, _text: &str) -> Option<(usize, usize)> {
    matches!(node.kind(), "string" | "template_string").then(|| inside(node, 1, 1)).flatten()
}

fn assignment<'t>(node: &Node<'t>, _text: &str) -> Option<Pair<'t>> {
    let (target, value) = match node.kind() {
        "variable_declarator" => ("name", "value"),
        "assignment_expression" | "assignment_pattern" => ("left", "right"),
        "pair" => ("key", "value"),
        // A class field: `field_definition` in JavaScript, `public_field_definition` in TypeScript.
        "field_definition" => ("property", "value"),
        "public_field_definition" => ("name", "value"),
        // A TypeScript parameter with a default.
        "required_parameter" | "optional_parameter" => ("pattern", "value"),
        _ => return None,
    };
    let target = node.child_by_field_name(target)?;
    // `this.token = …` assigns `token`.
    let target = if target.kind() == "member_expression" { target.child_by_field_name("property")? } else { target };
    Some((target, node.child_by_field_name(value)?))
}

fn comparison<'t>(node: &Node<'t>, _text: &str) -> Option<Pair<'t>> {
    if node.kind() != "binary_expression" {
        return None;
    }
    let op = node.child_by_field_name("operator")?;
    matches!(op.kind(), "==" | "===" | "!=" | "!==")
        .then(|| Some((node.child_by_field_name("left")?, node.child_by_field_name("right")?)))
        .flatten()
}

const EMPTY: &str = "an empty catch: the error is discarded without a trace";

fn handler(node: &Node, text: &str) -> Option<Handler> {
    match node.kind() {
        "catch_clause" => {
            let body = node.child_by_field_name("body")?;
            let row = node.start_position().row;
            statements(&body).is_empty().then(|| swallowed(node, text, Level::Medium, EMPTY, (node.start_byte(), row)))
        }
        "call_expression" => promise_catch(node, text),
        _ => None,
    }
}

/// `.catch(() => {})` discards the error; `.catch(() => null)` turns it into a
/// value the caller must handle — lossy but visible, so it counts low.
fn promise_catch(node: &Node, text: &str) -> Option<Handler> {
    let property = node.child_by_field_name("function")?.child_by_field_name("property")?;
    if text.get(property.byte_range()) != Some("catch") {
        return None;
    }
    let args = node.child_by_field_name("arguments")?;
    let callback = args.named_child(0).filter(|a| matches!(a.kind(), "arrow_function" | "function_expression"))?;
    let body = callback.child_by_field_name("body")?;
    // The key starts at `.catch`: what the receiver is does not change what the handler does.
    let from = (property.start_byte().saturating_sub(1), property.start_position().row);
    if body.kind() == "statement_block" {
        return statements(&body).is_empty().then(|| swallowed(node, text, Level::Medium, EMPTY, from));
    }
    is_plain_value(&body, text).then(|| {
        let message = "a catch that maps the error to a value: the error itself is discarded";
        swallowed(node, text, Level::Low, message, from)
    })
}

fn is_plain_value(value: &Node, text: &str) -> bool {
    let source = text.get(value.byte_range()).unwrap_or_default();
    let source: String = source.split_whitespace().collect();
    matches!(value.kind(), "null" | "undefined" | "false")
        || matches!(source.as_str(), "undefined" | "void0" | "[]" | "({})")
}

/// `from`: where the key starts, and the row the handler is reported at.
fn swallowed(node: &Node, text: &str, level: Level, message: &str, from: (usize, usize)) -> Handler {
    Handler {
        fault: Fault::Swallowed,
        level,
        message: message.to_owned(),
        key: key_of(text.get(from.0..node.end_byte()).unwrap_or_default()),
        row: from.1,
        why: (node.start_byte(), node.end_byte()),
    }
}
