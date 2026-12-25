//! The `text` capability for this pack (see ../text.rs).
use tree_sitter::Node;

mod answers;

use crate::lang::text::directive::is_nosemgrep;
use crate::lang::text::{
    Fault, Handler, Hatch, Level, Pair, Site, Text, binary_sides, inside, is_log, key_of, statements,
};
use answers::answers;

pub(in crate::lang) static CAP: Option<&Text> = Some(&Text {
    comments: "(comment) @comment",
    hatches: HATCHES,
    env_reads: Some(ENV_READS),
    env_defaults: Some(ENV_DEFAULTS),
    literal,
    assignment,
    comparison,
    handler: Some(handler),
    handler_calls: None,
    in_test: None,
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
        kind: "oxlint-disable-file",
        level: Level::Medium,
        what: "`oxlint-disable` without `-next-line` switches rules off for the rest of the file",
        site: Site::Comment(OXLINT_FILE),
    },
    Hatch {
        kind: "oxlint-disable",
        level: Level::Low,
        what: "`oxlint-disable-line` suppresses a lint rule",
        site: Site::Comment(OXLINT_LINE),
    },
    Hatch {
        kind: "biome-ignore-all",
        level: Level::Medium,
        what: "`biome-ignore-all` suppresses a rule for the whole file",
        site: Site::Comment(BIOME_ALL),
    },
    Hatch {
        kind: "biome-ignore-start",
        level: Level::Medium,
        what: "`biome-ignore-start` suppresses a rule until its `biome-ignore-end`",
        site: Site::Comment(BIOME_START),
    },
    Hatch {
        kind: "biome-ignore",
        level: Level::Low,
        what: "`biome-ignore` suppresses a lint rule",
        site: Site::Comment(BIOME_LINE),
    },
    Hatch {
        kind: "nosemgrep",
        level: Level::Low,
        what: "`nosemgrep` suppresses a Semgrep finding",
        site: Site::Directive(|n, text| is_nosemgrep(n, text, "//")),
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

// Oxlint reads a directive at the start of a comment, `//` or `/*`. What
// follows is nothing, a reason (`-- …`), or rules: a name with a `-`, a `/` or a `(`,
// or a plain word (`eqeqeq`) that ends the list or has a `,` after it. Other
// words are prose about the directive, which names no rule.
macro_rules! oxlint {
    ($directive:literal) => {
        concat!(r"^(?://|/\*)\s*oxlint-", $directive, r"(?:\s*(?:$|\*/)|\s+(?:-|[\w@]*[/(-]\w|[\w@]+\s*(?:$|,|\*/|-)))")
    };
}
const OXLINT_FILE: &str = oxlint!("disable");
const OXLINT_LINE: &str = oxlint!("disable-(?:next-)?line");

// Biome reads one per line of a comment, and only with what it ignores and a
// `:` before the reason. `biome-ignore-end` closes a range, and is no hatch.
macro_rules! biome {
    ($directive:literal) => {
        concat!(
            r"(?m)^[ \t]*(?://|/\*+|\*+)?[ \t]*",
            $directive,
            r"[ \t]+(?:(?:lint|assist|format|syntax|plugin|organizeImports)(?:/[\w/-]+)?(?:\([^)\n]*\))?[ \t]*)+:"
        )
    };
}
const BIOME_ALL: &str = biome!("biome-ignore-all");
const BIOME_START: &str = biome!("biome-ignore-start");
const BIOME_LINE: &str = biome!("biome-ignore");

/// `any` is a type only TypeScript's grammars have a node for.
fn is_any(node: &Node, text: &str) -> bool {
    node.kind() == "predefined_type" && text.get(node.byte_range()) == Some("any")
}

// `{ skip: true }` is a skip only as a test's options (#117): elsewhere it is data.
const TEST_SKIP: &str = r#"
(call_expression
  function: (member_expression object: (identifier) @_o property: (property_identifier) @_p) @hatch
  (#match? @_o "^(it|test|describe)$") (#eq? @_p "skip"))
(call_expression function: (identifier) @hatch (#match? @hatch "^(xit|xdescribe|xtest)$"))
(call_expression
  function: [
    (identifier) @_t
    (member_expression object: (identifier) @_t)
    (member_expression property: (property_identifier) @_t)
  ]
  arguments: (arguments (object (pair key: (property_identifier) @_k value: (true)) @hatch))
  (#match? @_t "^(it|test|describe|suite)$") (#eq? @_k "skip"))
"#;

const TEST_ONLY: &str = r#"
(call_expression
  function: (member_expression object: (identifier) @_o property: (property_identifier) @_p) @hatch
  (#match? @_o "^(it|test|describe)$") (#eq? @_p "only"))
"#;

// What the bundler sets on `import.meta.env` itself (Vite's, and Astro's
// `SITE` and `ASSETS_PREFIX`) is not configuration the app declares.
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
  (#eq? @_e "env")
  (#not-match? @name "^(MODE|DEV|PROD|SSR|BASE_URL|SITE|ASSETS_PREFIX)$"))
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
    binary_sides(node, &["==", "===", "!=", "!=="])
}

const EMPTY: &str = "an empty catch: the error is discarded without a trace";
const MASKED: &str = "a catch that answers the failure with a default: the caller cannot tell it from a real answer";
const LOG_RETHROW: &str = "the catch only logs and rethrows: let the error go on, and log it once where it is handled";

fn handler(node: &Node, text: &str) -> Option<Handler> {
    match node.kind() {
        "catch_clause" => {
            let body = statements(&node.child_by_field_name("body")?);
            let from = (node.start_byte(), node.start_position().row);
            let param = node.child_by_field_name("parameter").and_then(|p| text.get(p.byte_range()));
            let (fault, level, message) = match body.as_slice() {
                [] => (Fault::Swallowed, Level::Medium, EMPTY),
                [only] if returned(only).is_some_and(|v| is_default(&v, text) && !answers(node, &v, text)) => {
                    (Fault::Masked, Level::Medium, MASKED)
                }
                _ if logs_and_rethrows(&body, param, text) => (Fault::LogRethrow, Level::Low, LOG_RETHROW),
                _ => return None,
            };
            Some(handled(node, text, (fault, level, message), from))
        }
        "call_expression" => promise_catch(node, text),
        _ => None,
    }
}

/// `.catch(() => {})` discards the error; `.catch(() => null)` turns it into a
/// value the caller must handle — lossy but visible, so it counts low, and so
/// does `.catch(() => { return null; })`, which says the same.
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
    let mapped = "a catch that maps the error to a value: the error itself is discarded";
    if body.kind() != "statement_block" {
        return is_plain_value(&body, text).then(|| handled(node, text, (Fault::Swallowed, Level::Low, mapped), from));
    }
    let stmts = statements(&body);
    let verdict = match stmts.as_slice() {
        [] => (Fault::Swallowed, Level::Medium, EMPTY),
        [only] if returned(only).is_some_and(|v| is_plain_value(&v, text)) => (Fault::Swallowed, Level::Low, mapped),
        _ if logs_and_rethrows(&stmts, param_of(&callback, text), text) => (Fault::LogRethrow, Level::Low, LOG_RETHROW),
        _ => return None,
    };
    Some(handled(node, text, verdict, from))
}

/// What a `return` statement returns.
fn returned<'t>(stmt: &Node<'t>) -> Option<Node<'t>> {
    stmt.named_child(0).filter(|_| stmt.kind() == "return_statement")
}

/// A literal that carries nothing of the error: `null`, `[]`, `{}`, `0`, `-1`,
/// `""`. An object with fields (`{ ok: false, error: e }`) is a typed result;
/// `return false` is a predicate's answer to "could it be done?". Neither is a
/// default.
fn is_default(value: &Node, text: &str) -> bool {
    match value.kind() {
        "true" | "false" => false,
        "number" | "string" | "null" | "undefined" => true,
        "array" | "object" => value.named_child_count() == 0,
        "template_string" => !statements(value).iter().any(|c| c.kind() == "template_substitution"),
        "unary_expression" => value.named_child(0).is_some_and(|v| v.kind() == "number"),
        "parenthesized_expression" => value.named_child(0).is_some_and(|v| is_default(&v, text)),
        _ => is_plain_value(value, text),
    }
}

/// The callback's one parameter: `e => …`, `(e) => …`, `(e: unknown) => …`.
fn param_of<'t>(callback: &Node, text: &'t str) -> Option<&'t str> {
    let param = callback.child_by_field_name("parameter").or_else(|| {
        let first = callback.child_by_field_name("parameters")?.named_child(0)?;
        if first.kind() == "identifier" { Some(first) } else { first.child_by_field_name("pattern") }
    })?;
    text.get(param.byte_range())
}

/// A log call, then `throw e` of the caught name. `throw new Error("…", { cause:
/// e })` says what failed at this layer: context, not a rethrow.
fn logs_and_rethrows(stmts: &[Node], param: Option<&str>, text: &str) -> bool {
    let [log, throw] = stmts else { return false };
    let call = log.named_child(0).filter(|c| log.kind() == "expression_statement" && c.kind() == "call_expression");
    let logs = call
        .and_then(|c| c.child_by_field_name("function"))
        .is_some_and(|f| text.get(f.byte_range()).is_some_and(is_log));
    let thrown = throw.named_child(0).filter(|_| throw.kind() == "throw_statement");
    logs && param.is_some() && thrown.is_some_and(|e| e.kind() == "identifier" && text.get(e.byte_range()) == param)
}

fn is_plain_value(value: &Node, text: &str) -> bool {
    let source = text.get(value.byte_range()).unwrap_or_default();
    let source: String = source.split_whitespace().collect();
    matches!(value.kind(), "null" | "undefined" | "false")
        || matches!(source.as_str(), "undefined" | "void0" | "[]" | "({})")
}

/// `from`: where the key starts, and the row the handler is reported at.
fn handled(node: &Node, text: &str, (fault, level, message): (Fault, Level, &str), from: (usize, usize)) -> Handler {
    Handler {
        fault,
        level,
        message: message.to_owned(),
        key: key_of(text.get(from.0..node.end_byte()).unwrap_or_default()),
        row: from.1,
        why: (node.start_byte(), node.end_byte()),
    }
}
