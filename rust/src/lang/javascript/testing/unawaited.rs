//! An assertion that is a promise nobody waits for (#213, see ../../testing.rs,
//! `Hollow`): a statement of its own, so the test may end, and pass, before it
//! is decided.
use std::collections::HashSet;

use tree_sitter::Node;

use crate::lang::text_of;

/// What `waits` reads from a file's names: where it has `expect` from, and
/// whether a function in it is given Playwright's `{ page }`.
pub(super) const NAMES: &str = r#"
(import_statement
  (import_clause (named_imports (import_specifier !alias name: (identifier) @_expect (#eq? @_expect "expect"))))
  source: (string (string_fragment) @name (#match? @name "^(@playwright/test$|playwright/test$|\\.|@/|~|#)")))
(variable_declarator
  name: (object_pattern (shorthand_property_identifier_pattern) @_expect (#eq? @_expect "expect"))
  value: (call_expression
    function: (identifier) @_require (#eq? @_require "require")
    arguments: (arguments
      (string (string_fragment) @name (#match? @name "^(@playwright/test$|playwright/test$|\\.|@/|~|#)")))))
(formal_parameters (_ (shorthand_property_identifier_pattern) @name (#eq? @name "page")))
(formal_parameters (_ (object_pattern (shorthand_property_identifier_pattern) @name (#eq? @name "page"))))
"#;

/// Playwright's assertions that try again until they hold, and so are
/// promises. The rest of its `expect` is decided at once.
const RETRIES: &[&str] = &[
    "toBeAttached",
    "toBeChecked",
    "toBeDisabled",
    "toBeEditable",
    "toBeEmpty",
    "toBeEnabled",
    "toBeFocused",
    "toBeHidden",
    "toBeInViewport",
    "toBeOK",
    "toBeVisible",
    "toContainClass",
    "toContainText",
    "toHaveAccessibleDescription",
    "toHaveAccessibleErrorMessage",
    "toHaveAccessibleName",
    "toHaveAttribute",
    "toHaveClass",
    "toHaveCount",
    "toHaveCSS",
    "toHaveId",
    "toHaveJSProperty",
    "toHaveRole",
    "toHaveScreenshot",
    "toHaveText",
    "toHaveTitle",
    "toHaveURL",
    "toHaveValue",
    "toHaveValues",
    "toMatchAriaSnapshot",
    "toPass",
];

/// Whether the file's `expect` is Playwright's: imported from it, or from a
/// module of the repository's own (its fixtures) where a test takes `page`.
/// The names in `RETRIES` are jest-dom's too, and decided at once there.
fn playwright(names: &HashSet<&str>) -> bool {
    let own = |n: &&str| n.starts_with(['.', '~', '#']) || n.starts_with("@/");
    names.iter().any(|n| n.ends_with("playwright/test")) || names.contains("page") && names.iter().any(own)
}

/// Whether the assertion `site`, a whole chain, is a promise and a statement
/// by itself: not awaited, returned, kept, passed on or continued (`.catch(…)`).
pub(super) fn unawaited(site: Node, text: &str, names: &HashSet<&str>) -> bool {
    if site.kind() != "call_expression" || site.parent().is_none_or(|p| p.kind() != "expression_statement") {
        return false;
    }
    let Some((root, parts)) = parts(site, text) else { return false };
    let Some((last, before)) = parts.split_first() else { return false };
    match root {
        "assert" => matches!(*last, "rejects" | "doesNotReject") && before.iter().all(|p| *p == "strict"),
        "expect" if matches!(*last, "then" | "catch" | "finally") => false,
        "expect" => {
            before.iter().any(|p| matches!(*p, "resolves" | "rejects" | "poll"))
                || RETRIES.contains(last) && playwright(names)
        }
        _ => false,
    }
}

/// What a chain starts with and its members, the last first:
/// `expect(p).not.toBe(1)` is `expect` and `toBe`, `not`.
fn parts<'s>(site: Node, text: &'s str) -> Option<(&'s str, Vec<&'s str>)> {
    let (mut at, mut parts) = (site, Vec::new());
    loop {
        at = match at.kind() {
            "call_expression" => at.child_by_field_name("function")?,
            "member_expression" => {
                parts.push(text_of(&at.child_by_field_name("property")?, text));
                at.child_by_field_name("object")?
            }
            "identifier" => return Some((text_of(&at, text), parts)),
            _ => return None,
        };
    }
}
