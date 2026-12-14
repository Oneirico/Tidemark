//! The `health` capability for shell (see ../health.rs). Decisions as for
//! any language: each branch, loop and `case` arm, and each `&&` and `||`,
//! between commands (`a && b`) or inside a test (`[[ a && b ]]`).
use crate::lang::health::{Health, Stubs, never, none, nothing};

pub(in crate::lang) static CAP: Option<&Health> = Some(&Health {
    decisions: r#"
        [(if_statement) (elif_clause) (for_statement) (c_style_for_statement) (while_statement)
         (case_item) (ternary_expression)] @decision
        (list ["&&" "||"]) @decision
        (binary_expression operator: _ @op (#any-of? @op "&&" "||" "-a" "-o")) @decision
    "#,
    booleans: r#"
        (list ["&&" "||"] @operator)
        (binary_expression operator: _ @op (#any-of? @op "&&" "||" "-a" "-o")) @operator
    "#,
    // `elif` has no field for its condition; its test is its first command.
    conditions: r"
        (if_statement condition: (_) @condition)
        (while_statement condition: (_) @condition)
    ",
    // `elif` and `else` sit at their `if`'s level, an arm at its `case`'s.
    blocks: "[(if_statement) (for_statement) (c_style_for_statement) (while_statement) (case_statement)] @block",
    uncounted: none,
    stubs: Stubs {
        // `echo "not implemented" >&2`, and the same through a helper that
        // dies with it. A no-op body (`:`) is a hook left to override, not a stub.
        not_implemented: r#"
            (command
              name: (command_name) @_say (#any-of? @_say "echo" "printf" "die" "fail" "fatal" "abort")
              argument: [(string) (raw_string)] @message
              (#match? @message "^[\"']\\s*(?i:not\\s+(yet\\s+)?implemented|unimplemented)\\b")) @stub
        "#,
        is_abstract: never,
        empty_body: nothing,
    },
});
