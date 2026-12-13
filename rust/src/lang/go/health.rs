//! The `health` capability for Go (see ../health.rs). Decisions as the other
//! packs count them: every `if` and `for` (a bare `for {}` too, as Rust's
//! `loop`), each `&&`/`||`, and each `case` of a `switch` or `select`, the
//! `default` not, as a JavaScript `switch` is counted.
//!
//! `if err != nil { return err }` is a decision like any other `if`: it is a
//! branch the reader follows, and every pack counts the branch that handles an
//! error (`catch`, `except`). Go writes more of them; a Go function reaches a
//! limit sooner, as it reads.
use crate::lang::health::{Health, Stubs, never, none, nothing};

pub(in crate::lang) static CAP: Option<&Health> = Some(&Health {
    decisions: r#"
        [(if_statement) (for_statement) (expression_case) (type_case) (communication_case)] @decision
        (binary_expression operator: ["&&" "||"]) @decision
    "#,
    booleans: r#"(binary_expression operator: ["&&" "||"]) @operator"#,
    // `for cond {}` writes its condition as the statement's only child, with
    // no field; a `for` over a clause or a range has none of its own there.
    conditions: r"
        (if_statement condition: (_) @condition)
        (for_clause condition: (_) @condition)
        (for_statement . [(binary_expression) (unary_expression) (identifier) (call_expression)
          (parenthesized_expression) (selector_expression)] @condition)
    ",
    // A case sits at its `switch`'s level. A function literal is a function
    // of its own (see functions.rs), so what it holds is measured there.
    blocks: r"
        [(if_statement) (for_statement) (expression_switch_statement) (type_switch_statement) (select_statement)] @block
        (if_statement alternative: (if_statement) @chained)
    ",
    // functions.rs already leaves the receiver out of the count.
    uncounted: none,
    stubs: Stubs {
        // `panic("not implemented")` and its kin, as Rust's `panic!` with the
        // same message. Only a call is one: the words in a string elsewhere or
        // a comment are not code.
        not_implemented: r#"
            (call_expression
              function: (identifier) @_panic (#eq? @_panic "panic")
              arguments: (argument_list . [(interpreted_string_literal) (raw_string_literal)] @message)
              (#match? @message "^.\\s*(?i:not\\s+implemented|not\\s+yet\\s+implemented|todo|unimplemented)\\b")) @stub
        "#,
        // A method of an interface has no body and is not a function
        // (functions.rs), so a contract is never mistaken for a stub.
        is_abstract: never,
        // An empty func is a no-op default or callback as often as a stub.
        empty_body: nothing,
    },
});
