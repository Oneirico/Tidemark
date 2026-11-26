//! The `health` capability for JavaScript and TypeScript (see ../health.rs).
//! Decisions as ESLint's `complexity` counts them. `?.` and a TS optional
//! `x?:` are not ternaries, and `promise.catch(…)` is not a handler: the tree
//! tells them apart, where the line scanner needed look-behinds.
use crate::lang::health::{Health, Stubs, never, none, nothing};

pub(in crate::lang) static CAP: Option<&Health> = Some(&Health {
    decisions: r#"
        [(if_statement) (for_statement) (for_in_statement) (while_statement) (do_statement)
         (switch_case) (catch_clause) (ternary_expression)] @decision
        (binary_expression operator: ["&&" "||" "??"]) @decision
    "#,
    booleans: r#"(binary_expression operator: ["&&" "||"]) @operator"#,
    conditions: r"
        (if_statement condition: (_) @condition)
        (while_statement condition: (_) @condition)
        (do_statement condition: (_) @condition)
    ",
    // `catch` and `finally` sit at their `try`'s level; a `case` at its `switch`'s.
    blocks: r"
        [(if_statement) (for_statement) (for_in_statement) (while_statement) (do_statement)
         (switch_statement) (try_statement) (with_statement)] @block
        (else_clause (if_statement) @chained)
    ",
    uncounted: none,
    stubs: Stubs {
        // `throw new Error("not implemented")`, and the same without `new`,
        // which constructs the same error.
        not_implemented: r#"
            (throw_statement
              [(new_expression constructor: (identifier) @error arguments: (arguments . (_) @message))
               (call_expression function: (identifier) @error arguments: (arguments . (_) @message))]
              (#eq? @error "Error")
              (#match? @message "^[\"'`]\\s*(?i:not\\s+implemented|todo|unimplemented)\\b")) @stub
        "#,
        is_abstract: never,
        // An empty function is a no-op callback as often as a stub.
        empty_body: nothing,
    },
});
