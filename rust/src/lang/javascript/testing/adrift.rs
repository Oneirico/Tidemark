//! `Hollow::adrift` for JavaScript and TypeScript (#225, see ../../testing.rs).
//! What an async function throws is a rejection, so a helper that asserts
//! cannot fail the test that does not wait for it.

pub(super) const ADRIFT: &str = r#"
(expression_statement (call_expression function: (identifier) @name) @call)
(call_expression
  arguments: (arguments (identifier) @_signal (#any-of? @_signal "done" "resolve" "reject" "cb" "callback" "next" "end" "finish"))) @told

(function_declaration "async" name: (identifier) @async)
(variable_declarator name: (identifier) @async value: (arrow_function "async"))
(variable_declarator name: (identifier) @async value: (function_expression "async"))

(function_declaration name: (identifier) @bound)
(generator_function_declaration name: (identifier) @bound)
(variable_declarator name: (identifier) @bound)
(formal_parameters (_) @bound)
(formal_parameters (_ (identifier) @bound))
(arrow_function parameter: (identifier) @bound)
(array_pattern (identifier) @bound)
(rest_pattern (identifier) @bound)
(shorthand_property_identifier_pattern) @bound
"#;
