//! The `health` capability for Julia (see ../health.rs). A comprehension's
//! `for` and `if` branch as their statements do; `x[end]` and a `do` block
//! are not control flow, which the tree knows without bracket counting.
use crate::lang::health::{Health, Stubs, never, none, nothing};

pub(in crate::lang) static CAP: Option<&Health> = Some(&Health {
    decisions: r#"
        [(if_statement) (elseif_clause) (for_statement) (while_statement) (catch_clause)
         (ternary_expression) (for_clause) (if_clause)] @decision
        (binary_expression (operator) @op (#any-of? @op "&&" "||")) @decision
    "#,
    booleans: r#"(binary_expression (operator) @op (#any-of? @op "&&" "||")) @operator"#,
    conditions: r"
        (if_statement condition: (_) @condition)
        (elseif_clause condition: (_) @condition)
        (while_statement condition: (_) @condition)
    ",
    // `elseif`, `else`, `catch` and `finally` sit at their statement's level;
    // `let`, `begin` and `do` scope names but decide nothing.
    blocks: "[(if_statement) (for_statement) (while_statement) (try_statement)] @block",
    uncounted: none,
    stubs: Stubs {
        not_implemented: r#"
            (call_expression (identifier) @error (argument_list . (string_literal) @message)
              (#eq? @error "error")
              (#match? @message "^\"\\s*(?i:not\\s+implemented|todo|unimplemented)\\b")) @stub
        "#,
        is_abstract: never,
        empty_body: nothing,
    },
});
