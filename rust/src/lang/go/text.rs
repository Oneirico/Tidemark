//! The `text` capability for Go (see ../text.rs). Go's hatches are linter
//! directives in comments (`//nolint`, staticcheck's `//lint:ignore`, gosec's
//! `#nosec`), `//go:linkname`, an `import "unsafe"`, and a test skipped
//! whatever the run. Go keeps its tests in `_test.go` files of their own, so
//! nothing here tells test code apart (`in_test`).
use tree_sitter::Node;

mod handlers;

use crate::lang::modules::inside as within_kind;
use crate::lang::text::{Hatch, Level, Pair, Site, Text, inside};
use crate::lang::text_of;

pub(in crate::lang) static CAP: Option<&Text> = Some(&Text {
    comments: "(comment) @comment",
    hatches: HATCHES,
    env_reads: Some(ENV_READS),
    env_defaults: Some(ENV_DEFAULTS),
    literal,
    assignment,
    comparison,
    handler: Some(handlers::handler),
    in_test: None,
});

// The bare `//nolint` ends the directive where a qualified one goes on with `:`.
static HATCHES: &[Hatch] = &[
    Hatch {
        kind: "nolint-bare",
        level: Level::Medium,
        what: "bare `//nolint` silences every linter on the line",
        site: Site::Comment(r"(?i)^//\s*nolint(?:$|[^:\w])"),
    },
    Hatch {
        kind: "nolint",
        level: Level::Low,
        what: "`//nolint:` suppresses a linter",
        site: Site::Comment(r"(?i)^//\s*nolint:"),
    },
    Hatch {
        kind: "lint-ignore-file",
        level: Level::Medium,
        what: "`//lint:file-ignore` silences a check for the whole file",
        site: Site::Comment(r"^//lint:file-ignore\b"),
    },
    Hatch {
        kind: "lint-ignore",
        level: Level::Low,
        what: "`//lint:ignore` suppresses a check",
        site: Site::Comment(r"^//lint:ignore\b"),
    },
    Hatch {
        kind: "nosec",
        level: Level::Low,
        what: "`#nosec` suppresses a security finding",
        site: Site::Comment(r"(?:^//|\s)#nosec\b"),
    },
    Hatch {
        kind: "linkname",
        level: Level::Medium,
        what: "`//go:linkname` reaches another package's unexported symbol past its API",
        site: Site::Comment(r"^//go:linkname\b"),
    },
    Hatch {
        kind: "unsafe",
        level: Level::High,
        what: "`import \"unsafe\"` sets aside the type system's memory-safety guarantees",
        site: Site::Query(r#"(import_spec path: (interpreted_string_literal) @hatch (#eq? @hatch "\"unsafe\""))"#),
    },
    Hatch {
        kind: "test-skip",
        level: Level::Low,
        what: "a test is skipped unconditionally",
        site: Site::Node(is_skip),
    },
];

/// `t.Skip(…)`, `t.Skipf(…)`, `t.SkipNow()` that no condition guards. One
/// under an `if` or a `case` skips some runs only (`testing.Short()`, a
/// missing tool): the established way to keep a slow or local test out of
/// some runs, not a hatch.
fn is_skip(node: &Node, text: &str) -> bool {
    if node.kind() != "call_expression" {
        return false;
    }
    let callee = node.child_by_field_name("function").filter(|f| f.kind() == "selector_expression");
    let method = callee.and_then(|c| c.child_by_field_name("field")).map(|f| text_of(&f, text));
    let receiver = callee.and_then(|c| c.child_by_field_name("operand")).is_some_and(|o| o.kind() == "identifier");
    receiver && matches!(method, Some("Skip" | "Skipf" | "SkipNow")) && !within_kind(node, CONDITIONS)
}

const CONDITIONS: &[&str] = &["if_statement", "expression_case", "type_case", "communication_case", "default_case"];

/// `os.Getenv("X")`, `os.LookupEnv("X")`, and `syscall`'s.
const ENV_READS: &str = r#"
(call_expression
  function: (selector_expression operand: (identifier) @_os field: (field_identifier) @_get)
  arguments: (argument_list . (interpreted_string_literal (interpreted_string_literal_content) @name))
  (#any-of? @_os "os" "syscall") (#any-of? @_get "Getenv" "LookupEnv"))
"#;

/// `cmp.Or(os.Getenv("X"), "fallback")`: Go 1.22's way to write a default.
const ENV_DEFAULTS: &str = r#"
(call_expression
  function: (selector_expression operand: (identifier) @_cmp field: (field_identifier) @_or)
  arguments: (argument_list
    . (call_expression
        function: (selector_expression operand: (identifier) @_os field: (field_identifier) @_get)
        arguments: (argument_list . (interpreted_string_literal (interpreted_string_literal_content) @name)))
    . [(interpreted_string_literal) (raw_string_literal)] @value)
  (#eq? @_cmp "cmp") (#eq? @_or "Or") (#any-of? @_os "os" "syscall") (#eq? @_get "Getenv"))
"#;

/// Between the quotes or the backquotes.
fn literal(node: &Node, _text: &str) -> Option<(usize, usize)> {
    matches!(node.kind(), "interpreted_string_literal" | "raw_string_literal").then(|| inside(node, 1, 1)).flatten()
}

/// `token = "…"`, `token := "…"`, `const token = "…"`, `Config{Token: "…"}`.
/// One name given one value: `a, b := f()` pairs nothing with a literal.
fn assignment<'t>(node: &Node<'t>, text: &str) -> Option<Pair<'t>> {
    let (target, value) = match node.kind() {
        "assignment_statement" | "short_var_declaration" => {
            (only(node.child_by_field_name("left")?)?, only(node.child_by_field_name("right")?)?)
        }
        "const_spec" | "var_spec" => {
            let mut cursor = node.walk();
            let mut names = node.children_by_field_name("name", &mut cursor);
            let name = names.next().filter(|_| names.next().is_none())?;
            (name, only(node.child_by_field_name("value")?)?)
        }
        "keyed_element" => {
            (node.child_by_field_name("key")?.named_child(0)?, node.child_by_field_name("value")?.named_child(0)?)
        }
        _ => return None,
    };
    // `cfg.Token = …` assigns `Token`.
    let target = if target.kind() == "selector_expression" { target.child_by_field_name("field")? } else { target };
    // `_ = …` names nothing.
    (text_of(&target, text) != "_").then_some((target, value))
}

/// The one expression of a list of one.
fn only(list: Node) -> Option<Node> {
    if list.kind() != "expression_list" {
        return Some(list);
    }
    (list.named_child_count() == 1).then(|| list.named_child(0)).flatten()
}

fn comparison<'t>(node: &Node<'t>, _text: &str) -> Option<Pair<'t>> {
    if node.kind() != "binary_expression" {
        return None;
    }
    let op = node.child_by_field_name("operator")?;
    matches!(op.kind(), "==" | "!=")
        .then(|| Some((node.child_by_field_name("left")?, node.child_by_field_name("right")?)))
        .flatten()
}

#[cfg(test)]
mod tests;
