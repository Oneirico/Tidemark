//! `Hollow::adrift` for Python (#225, see ../../testing.rs). A call of an
//! `async def` that nothing awaits only makes a coroutine: what it would have
//! asserted never runs.

/// A decorator may make an ordinary function of one (`@async_to_sync`).
pub(super) const ADRIFT: &str = r#"
(expression_statement (call function: (identifier) @name) @call)
(expression_statement (call
  function: (attribute
    object: (identifier) @_self (#any-of? @_self "self" "cls")
    attribute: (identifier) @name)) @call)

(function_definition "async" name: (identifier) @async)

(function_definition name: (identifier) @bound)
(decorated_definition definition: (function_definition name: (identifier) @other))
(parameters (identifier) @bound)
(parameters (_ (identifier) @bound))
(assignment left: (identifier) @bound)
(pattern_list (identifier) @bound)
(for_statement left: (identifier) @bound)
(as_pattern_target (identifier) @bound)
"#;
