//! The `health` capability for Rust (see ../health.rs). Decisions as the other
//! packs count them: every branch and loop, `loop` too (ESLint counts
//! `while (true)`), and each `&&`/`||`, a let chain's among them. A `match`
//! with n arms is n paths, so each arm after the first is one decision, as a
//! `switch` with a `default` is one per `case`; a guard is one more, since a
//! failed guard falls through to the next arm. `let … else` branches as the
//! `if let … else` it replaces does.
//!
//! The try operator `?` is not a decision: it is an early return, and no pack
//! counts `return` or `throw`. Counting it would rank idiomatic error handling
//! as tangled and push code back towards nested `match`es.
use crate::lang::health::{Health, Stubs, never, none, nothing};

pub(in crate::lang) static CAP: Option<&Health> = Some(&Health {
    decisions: r#"
        [(if_expression) (while_expression) (for_expression) (loop_expression)] @decision
        (match_block (match_arm) (match_arm) @decision)
        (match_pattern condition: (_)) @decision
        (let_declaration alternative: (block)) @decision
        (binary_expression operator: ["&&" "||"]) @decision
        (let_chain "&&" @decision)
    "#,
    booleans: r#"
        (binary_expression operator: ["&&" "||"]) @operator
        (let_chain "&&" @operator)
    "#,
    // A guard is read as a condition: `x if a && b && c =>` is as hard to
    // follow as the same `if`.
    conditions: r"
        (if_expression condition: (_) @condition)
        (while_expression condition: (_) @condition)
        (match_pattern condition: (_) @condition)
    ",
    // An arm sits at its `match`'s level. A closure is a function of its own
    // (see functions.rs), so what it holds is measured there. What a
    // `let … else` diverges with nests, as an `if`'s body would.
    blocks: r"
        [(if_expression) (match_expression) (for_expression) (while_expression) (loop_expression)] @block
        (else_clause (if_expression) @chained)
        (let_declaration alternative: (block) @block)
    ",
    // functions.rs already leaves the receiver out of the count.
    uncounted: none,
    stubs: Stubs {
        // `todo!()` and `unimplemented!()` say so whatever their message;
        // `panic!` only when its message does. Only a macro call is one: the
        // same words in a string or a comment are not code.
        not_implemented: r#"
            (macro_invocation
              macro: [(identifier) @name (scoped_identifier name: (identifier) @name)]
              (#any-of? @name "todo" "unimplemented")) @stub
            (macro_invocation
              macro: [(identifier) @name (scoped_identifier name: (identifier) @name)]
              (token_tree . (string_literal) @message)
              (#eq? @name "panic")
              (#match? @message "^\"\\s*(?i:not\\s+implemented|todo|unimplemented)\\b")) @stub
        "#,
        // A trait method without a body is not a function (functions.rs), so
        // a contract is never mistaken for a stub.
        is_abstract: never,
        // An empty `fn` is a no-op default or callback as often as a stub.
        empty_body: nothing,
    },
});

#[cfg(test)]
mod tests;
