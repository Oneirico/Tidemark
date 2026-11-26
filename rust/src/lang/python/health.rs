//! The `health` capability for Python (see ../health.rs). Decisions as Lizard
//! counts them, with each `and`/`or` one. A comprehension's `for` and `if`
//! and the conditional expression branch as their statements do.
use tree_sitter::Node;

use crate::lang::health::{Health, Stubs};
use crate::lang::text_of;

pub(in crate::lang) static CAP: Option<&Health> = Some(&Health {
    decisions: r"
        [(if_statement) (elif_clause) (for_statement) (while_statement) (except_clause)
         (boolean_operator) (case_clause) (for_in_clause) (if_clause) (conditional_expression)] @decision
    ",
    booleans: "(boolean_operator) @operator",
    conditions: r"
        (if_statement condition: (_) @condition)
        (elif_clause condition: (_) @condition)
        (while_statement condition: (_) @condition)
    ",
    // `with` nests no decision; `elif`, `else`, `except` and `finally` sit at
    // their statement's level, a `case` at its `match`'s.
    blocks: "[(if_statement) (for_statement) (while_statement) (try_statement) (match_statement)] @block",
    uncounted,
    stubs: Stubs {
        not_implemented: r#"
            (raise_statement [(identifier) @error (call function: (identifier) @error)]
              (#eq? @error "NotImplementedError")) @stub
        "#,
        is_abstract,
        empty_body,
    },
});

/// A method's receiver and the `*` and `/` markers are declared, not passed.
fn uncounted(node: Node, text: &str) -> usize {
    let Some(params) = node.child_by_field_name("parameters") else { return 0 };
    let mut cursor = params.walk();
    let mut n = 0;
    for (i, p) in params.named_children(&mut cursor).enumerate() {
        let receiver = i == 0 && p.kind() == "identifier" && matches!(text_of(&p, text), "self" | "cls");
        if receiver || matches!(p.kind(), "keyword_separator" | "positional_separator") {
            n += 1;
        }
    }
    n
}

/// Decorated `@abstractmethod` (or `@abc.abstractmethod`): its own decorators only.
fn is_abstract(node: Node, text: &str) -> bool {
    let Some(decorated) = node.parent().filter(|p| p.kind() == "decorated_definition") else { return false };
    let mut cursor = decorated.walk();
    decorated
        .named_children(&mut cursor)
        .filter(|d| d.kind() == "decorator")
        .any(|d| matches!(text_of(&d, text).trim_start_matches('@').trim(), "abstractmethod" | "abc.abstractmethod"))
}

/// What a body that does nothing is. `...` is left alone: by convention it is
/// a Protocol's or an overload's, which declare rather than defer.
const EMPTY: &[&str] = &[
    "pass",
    "return",
    "return None",
    "return {}",
    "return []",
    "return \"\"",
    "return ''",
    "return 0",
    "return False",
];

/// A body of one statement that does nothing, in a function that is neither
/// abstract nor a dunder (`__init__` may rightly do nothing). A docstring or a
/// comment in the body says why it is empty, so it is not reported.
fn empty_body(node: Node, text: &str) -> Option<String> {
    let name = text_of(&node.child_by_field_name("name")?, text);
    if is_abstract(node, text) || (name.len() > 4 && name.starts_with("__") && name.ends_with("__")) {
        return None;
    }
    let body = node.child_by_field_name("body")?;
    let mut cursor = body.walk();
    let mut statements = body.named_children(&mut cursor);
    let only = statements.next()?;
    if statements.next().is_some() || has_comment(node) {
        return None;
    }
    let statement = text_of(&only, text).split_whitespace().collect::<Vec<_>>().join(" ");
    EMPTY.contains(&statement.as_str()).then_some(statement)
}

/// The grammar hangs a comment before the first statement on the `def`, not
/// on its block, so the whole definition is searched.
fn has_comment(node: Node) -> bool {
    let mut cursor = node.walk();
    let mut stack = vec![node];
    while let Some(n) = stack.pop() {
        if n.kind() == "comment" {
            return true;
        }
        stack.extend(n.children(&mut cursor));
    }
    false
}
