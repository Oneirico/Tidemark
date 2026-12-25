//! The `text` capability for this pack (see ../text.rs).
use tree_sitter::Node;

mod directives;
mod ruff;
mod suppress;
mod typing;

use crate::lang::modules::inside;
use crate::lang::text::{Fault, Handler, Hatch, Level, Pair, Site, Text, is_log, key_of, statements};
use crate::lang::text_of;
use typing::{is_any, is_getattr_forward};

pub(in crate::lang) static CAP: Option<&Text> = Some(&Text {
    comments: "(comment) @comment",
    hatches: HATCHES,
    env_reads: Some(ENV_READS),
    env_defaults: Some(ENV_DEFAULTS),
    literal,
    assignment,
    comparison,
    handler: Some(handler),
    handler_calls: Some(suppress::suppressed),
    in_test: None,
});

// The bare forms end the directive where a qualified one would go on: a `:`
// for `noqa`, a `[` for `type: ignore`.
static HATCHES: &[Hatch] = &[
    Hatch {
        kind: "noqa-bare",
        level: Level::Medium,
        what: "bare `# noqa` silences every rule on the line",
        site: Site::Comment(r"(?i)#\s*noqa\s*(?:$|[^:\s])"),
    },
    Hatch {
        kind: "noqa",
        level: Level::Low,
        what: "`# noqa:` suppresses a lint rule",
        site: Site::Comment(r"(?i)#\s*noqa\s*:"),
    },
    Hatch {
        kind: "type-ignore-bare",
        level: Level::Medium,
        what: "bare `# type: ignore` silences every type error",
        site: Site::Comment(r"#\s*type:\s*ignore(?:$|[^\[])"),
    },
    Hatch {
        kind: "type-ignore",
        level: Level::Low,
        what: "`# type: ignore[...]` suppresses a type error",
        site: Site::Comment(r"#\s*type:\s*ignore\["),
    },
    Hatch {
        kind: "pyright-ignore",
        level: Level::Low,
        what: "`# pyright: ignore` suppresses a type error",
        site: Site::Comment(r"#\s*pyright:\s*ignore"),
    },
    Hatch {
        kind: "ruff-noqa-file",
        level: Level::Medium,
        what: "`# ruff: noqa` suppresses lint rules for the whole file",
        site: Site::Directive(directives::is_ruff_file),
    },
    Hatch {
        kind: "ruff-ignore-file",
        level: Level::Medium,
        what: "`# ruff: file-ignore[...]`, or a `disable[...]` never enabled again, suppresses lint rules for the file",
        site: Site::Directive(ruff::is_ignore_file),
    },
    Hatch {
        kind: "ruff-ignore",
        level: Level::Low,
        what: "`# ruff: ignore[...]` or `disable[...]` suppresses a lint rule",
        site: Site::Directive(ruff::is_ignore),
    },
    Hatch {
        kind: "flake8-noqa-file",
        level: Level::Medium,
        what: "`# flake8: noqa` suppresses lint rules for the whole file",
        site: Site::Directive(directives::is_flake8_file),
    },
    Hatch {
        kind: "mypy-ignore-errors",
        level: Level::Medium,
        what: "`# mypy: ignore-errors` silences every type error in the file",
        site: Site::Directive(directives::is_mypy_file),
    },
    Hatch {
        kind: "pyright-file",
        level: Level::Medium,
        what: "`# pyright: basic`, or a rule set to `false`, loosens type checking for the whole file",
        site: Site::Directive(directives::is_pyright_file),
    },
    Hatch {
        kind: "ty-ignore-file",
        level: Level::Medium,
        what: "`# ty: ignore` before any code suppresses type errors in the whole file",
        site: Site::Directive(directives::is_ty_file),
    },
    Hatch {
        kind: "ty-ignore",
        level: Level::Low,
        what: "`# ty: ignore` suppresses a type error",
        site: Site::Directive(directives::is_ty_line),
    },
    Hatch {
        kind: "pylint-disable-file",
        level: Level::Medium,
        what: "`# pylint: disable` at module level, or `skip-file`, switches rules off for the rest of the file",
        site: Site::Directive(directives::is_pylint_file),
    },
    Hatch {
        kind: "pylint-disable",
        level: Level::Low,
        what: "`# pylint: disable` suppresses a lint rule",
        site: Site::Directive(directives::is_pylint_line),
    },
    Hatch {
        kind: "nosec",
        level: Level::Low,
        what: "`# nosec` suppresses a security finding",
        site: Site::Directive(directives::is_nosec),
    },
    Hatch {
        kind: "nosemgrep",
        level: Level::Low,
        what: "`# nosemgrep` suppresses a Semgrep finding",
        site: Site::Directive(directives::is_semgrep),
    },
    Hatch {
        kind: "no-cover",
        level: Level::Low,
        what: "`# pragma: no cover` hides code from coverage",
        site: Site::Comment(r"#\s*pragma:\s*no\s*cover"),
    },
    Hatch {
        kind: "test-skip",
        level: Level::Low,
        what: "a test is skipped unconditionally",
        site: Site::Node(is_skip),
    },
    Hatch {
        kind: "any",
        level: Level::Low,
        what: "`Any` in an annotation opts out of the type system",
        site: Site::Node(is_any),
    },
    Hatch {
        kind: "getattr-forward",
        level: Level::Medium,
        what: "a `__getattr__` that forwards to a wrapped object: the class's interface is whatever that object has",
        site: Site::Node(is_getattr_forward),
    },
    Hatch { kind: "test-xfail", level: Level::Low, what: "a test is expected to fail", site: Site::Query(TEST_XFAIL) },
];

/// A skip mark on a test (`@pytest.mark.skip`, `@unittest.skip(…)`), or a
/// `pytest.skip()` no condition guards. One under an `if`, an `except` or a
/// conditional expression skips some runs only (#117): `dark-tests` reads
/// that kind, a skip that depends on where it runs.
fn is_skip(node: &Node, text: &str) -> bool {
    if node.kind() != "attribute" {
        return false;
    }
    let parent = node.parent();
    let called = parent.filter(|p| p.kind() == "call" && p.child_by_field_name("function") == Some(*node));
    // What the mark is applied by: the call it is the callee of, or itself.
    let applied = called.map_or(parent, |c| c.parent());
    let at = text_of(node, text);
    if matches!(at, "pytest.mark.skip" | "unittest.skip") {
        return applied.is_some_and(|p| p.kind() == "decorator");
    }
    at == "pytest.skip" && called.is_some() && !inside(node, CONDITIONS)
}

const CONDITIONS: &[&str] =
    &["if_statement", "conditional_expression", "except_clause", "boolean_operator", "case_clause"];

const TEST_XFAIL: &str = r#"
(decorator (attribute) @hatch (#eq? @hatch "pytest.mark.xfail"))
(decorator (call function: (attribute) @hatch (#eq? @hatch "pytest.mark.xfail")))
"#;

// `from os import environ, getenv` reads the environment as surely as `os.` does.
const ENV_READS: &str = r#"
(call
  function: [(attribute) (identifier)] @_f
  arguments: (argument_list . (string (string_content) @name))
  (#match? @_f "^((os\\.)?environ\\.get|(os\\.)?getenv)$"))
(subscript
  value: [(attribute) (identifier)] @_v
  subscript: (string (string_content) @name)
  (#match? @_v "^(os\\.)?environ$"))
"#;

const ENV_DEFAULTS: &str = r#"
(call
  function: [(attribute) (identifier)] @_f
  arguments: (argument_list . (string (string_content) @name) . (string) @value)
  (#match? @_f "^((os\\.)?environ\\.get|(os\\.)?getenv)$"))
"#;

/// Between `string_start` and `string_end`, so a prefix (`f`, `r`, `b`) and a
/// triple quote are both outside it.
fn literal(node: &Node, _text: &str) -> Option<(usize, usize)> {
    if node.kind() != "string" {
        return None;
    }
    let start = node.child(0).filter(|c| c.kind() == "string_start")?;
    let end = node.child(node.child_count().checked_sub(1)?).filter(|c| c.kind() == "string_end")?;
    Some((start.end_byte(), end.start_byte()))
}

fn assignment<'t>(node: &Node<'t>, _text: &str) -> Option<Pair<'t>> {
    let (target, value) = match node.kind() {
        "assignment" => ("left", "right"),
        "keyword_argument" | "default_parameter" | "typed_default_parameter" => ("name", "value"),
        "pair" => ("key", "value"),
        _ => return None,
    };
    let target = node.child_by_field_name(target)?;
    // `self.token = …` assigns `token`.
    let target = if target.kind() == "attribute" { target.child_by_field_name("attribute")? } else { target };
    Some((target, node.child_by_field_name(value)?))
}

fn comparison<'t>(node: &Node<'t>, _text: &str) -> Option<Pair<'t>> {
    if node.kind() != "comparison_operator" || node.child_count() != 3 {
        return None;
    }
    let op = node.child(1)?;
    matches!(op.kind(), "==" | "!=").then(|| Some((node.child(0)?, node.child(2)?))).flatten()
}

fn handler(node: &Node, text: &str) -> Option<Handler> {
    if node.kind() != "except_clause" {
        return None;
    }
    let broad = node.child_by_field_name("value").is_none_or(|v| catches_all(&v, text));
    let body = statements(node).into_iter().find(|c| c.kind() == "block")?;
    let stmts = statements(&body);
    let first = stmts.first()?;
    let (fault, level, message) = classify(node, &stmts, broad, text)?;
    // The header, `except Exception:`: the body is what changes, not what is caught.
    let header = text.get(node.start_byte()..body.start_byte()).unwrap_or_default();
    Some(Handler {
        fault,
        level,
        message,
        key: key_of(header),
        row: node.start_position().row,
        why: (node.start_byte(), first.end_byte()),
    })
}

fn classify(node: &Node, stmts: &[Node], broad: bool, text: &str) -> Option<(Fault, Level, String)> {
    let first = stmts.first()?;
    let said = text.get(first.byte_range()).unwrap_or_default().trim();
    let only = stmts.len() == 1;
    Some(match (only && does_nothing(first, broad), broad) {
        (true, true) => {
            (Fault::Swallowed, Level::High, format!("a broad exception handler that does nothing (`{said}`)"))
        }
        (true, false) => {
            (Fault::Swallowed, Level::Medium, format!("an exception handler that does nothing (`{said}`)"))
        }
        // A narrow handler's default answers the failure it names (`except
        // KeyError: return 0`); a broad one answers every bug the same way.
        _ if broad && only && masks(first, text) => (
            Fault::Masked,
            Level::High,
            format!("a broad exception handler that answers every failure with a default (`{said}`)"),
        ),
        _ if logs_and_rethrows(node, stmts, text) => (Fault::LogRethrow, Level::Low, LOG_RETHROW.to_owned()),
        // Cleanup, then the error goes on (#118): nothing is handled, so
        // nothing is caught too broadly — TypeScript's `catch` gives it nothing too.
        (false, true) if stmts.last().is_some_and(|r| reraises(node, r, text)) => return None,
        (false, true) => {
            (Fault::Broad, Level::Medium, "catches every exception; name the failure being handled".to_owned())
        }
        (false, false) => return None,
    })
}

const LOG_RETHROW: &str =
    "the handler only logs and rethrows: let the error go on, and log it once where it is handled";

/// `return []`, `return 0`, `return ""`, `return {}`, `return dict()`. `return
/// None` is the handler doing nothing, counted as swallowed; `return False` is
/// a predicate's answer to "could it be done?", not a default.
fn masks(stmt: &Node, text: &str) -> bool {
    let value = stmt.named_child(0).filter(|_| stmt.kind() == "return_statement");
    value.is_some_and(|v| is_default(&v, text))
}

fn is_default(value: &Node, text: &str) -> bool {
    match value.kind() {
        "integer" | "float" => true,
        "list" | "dictionary" | "tuple" | "set" => value.named_child_count() == 0,
        // An f-string carries what went wrong; a plain one does not.
        "string" => !statements(value).iter().any(|c| c.kind() == "interpolation"),
        "unary_operator" => value.named_child(0).is_some_and(|v| matches!(v.kind(), "integer" | "float")),
        "call" => {
            let empty = value.child_by_field_name("arguments").is_some_and(|a| a.named_child_count() == 0);
            let name = value.child_by_field_name("function").and_then(|f| text.get(f.byte_range()));
            empty && matches!(name, Some("list" | "dict" | "set" | "tuple" | "str" | "int" | "float"))
        }
        _ => false,
    }
}

/// A log call, then `raise` or `raise e` of the bound name. `raise X(…) from e`
/// says what failed at this layer: context, not a rethrow.
fn logs_and_rethrows(node: &Node, stmts: &[Node], text: &str) -> bool {
    let [log, raise] = stmts else { return false };
    let call = log.named_child(0).filter(|c| log.kind() == "expression_statement" && c.kind() == "call");
    let logs = call
        .and_then(|c| c.child_by_field_name("function"))
        .is_some_and(|f| text.get(f.byte_range()).is_some_and(is_log));
    logs && raise.child_by_field_name("cause").is_none() && reraises(node, raise, text)
}

/// `raise`, `raise e` of the bound name, or `raise … from …`: the error goes on.
/// `from None` drops the cause: the error is replaced, as by `raise X(…)`.
fn reraises(node: &Node, raise: &Node, text: &str) -> bool {
    let bound = node
        .child_by_field_name("value")
        .filter(|v| v.kind() == "as_pattern")
        .and_then(|v| v.child_by_field_name("alias"))
        .and_then(|a| text.get(a.byte_range()));
    raise.kind() == "raise_statement"
        && (raise.child_by_field_name("cause").is_some_and(|c| c.kind() != "none")
            || match raise.named_child(0) {
                None => true,
                Some(e) => e.kind() == "identifier" && text.get(e.byte_range()) == bound,
            })
}

/// `Exception` or `BaseException`, alone, in a tuple, or bound with `as`.
fn catches_all(value: &Node, text: &str) -> bool {
    match value.kind() {
        "as_pattern" | "tuple" | "parenthesized_expression" => {
            let mut cursor = value.walk();
            let parts: Vec<Node> = value.named_children(&mut cursor).collect();
            // `as` binds a name; only what comes before it is caught.
            let caught = if value.kind() == "as_pattern" { parts.into_iter().take(1).collect() } else { parts };
            caught.iter().any(|p| catches_all(p, text))
        }
        _ => matches!(text.get(value.byte_range()), Some("Exception" | "BaseException")),
    }
}

/// A broad handler that returns or continues hides every failure; a narrow
/// one doing the same is often the point (`except KeyError: return None`), so
/// only `pass` and `...` count there.
fn does_nothing(stmt: &Node, broad: bool) -> bool {
    let ellipsis = stmt.kind() == "expression_statement" && stmt.named_child(0).is_some_and(|e| e.kind() == "ellipsis");
    let quiet = match stmt.kind() {
        "continue_statement" => true,
        "return_statement" => stmt.named_child(0).is_none_or(|v| v.kind() == "none"),
        _ => false,
    };
    stmt.kind() == "pass_statement" || ellipsis || (broad && quiet)
}
