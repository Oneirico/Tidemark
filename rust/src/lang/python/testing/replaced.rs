//! A Python test that a later function of its name replaces before anything
//! collects it (see ../../testing.rs, `Hollow`).
use std::sync::LazyLock;

use regex::Regex;
use tree_sitter::Node;

use crate::lang::text_of;

/// Decorators known to hand the function back without keeping it anywhere.
/// Any other may register it (`@test()`, `@app.tool`, `@overload`), and what
/// is registered runs whatever its name comes to mean.
static KEEPS_NOTHING: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"^(?:(?:pytest\.)?mark\.|(?:(?:unittest\.)?mock\.)?patch\b|(?:unittest\.)?(?:skip(?:If|Unless)?|expectedFailure)\b|(?:hypothesis\.)?(?:given|settings|example)\b|(?:static|class)method$)",
    )
    .ok()
});

/// Whether a later statement of the block that defines `test` defines a
/// function of the same name. A branch of an `if` or a `try` is another
/// block: only one of its functions may ever be defined.
pub(super) fn replaced(test: Node, text: &str) -> bool {
    let Some(name) = name_of(test, text) else { return false };
    let statement = test.parent().filter(|p| p.kind() == "decorated_definition").unwrap_or(test);
    if decorators(statement).iter().any(|d| !keeps_nothing(*d, text)) {
        return false;
    }
    let mut next = statement.next_named_sibling();
    while let Some(at) = next {
        let defined = at.child_by_field_name("definition").unwrap_or(at);
        let again = defined.kind() == "function_definition" && name_of(defined, text) == Some(name);
        // Read before it is replaced (`suite.add(test_a)`, `@test_a.register`), it may still run.
        if decorators(at).iter().any(|d| reads(*d, name, text)) || (!again && reads(at, name, text)) {
            return false;
        }
        if again {
            return true;
        }
        next = at.next_named_sibling();
    }
    false
}

fn name_of<'s>(function: Node, text: &'s str) -> Option<&'s str> {
    function.child_by_field_name("name").map(|n| text_of(&n, text))
}

fn decorators(statement: Node) -> Vec<Node> {
    let mut cursor = statement.walk();
    statement.named_children(&mut cursor).filter(|c| c.kind() == "decorator").collect()
}

fn keeps_nothing(decorator: Node, text: &str) -> bool {
    let written = decorator.named_child(0).map_or("", |e| text_of(&e, text));
    KEEPS_NOTHING.as_ref().is_some_and(|r| r.is_match(written))
}

/// Whether `node` names `name` where it runs at once: a function's body runs
/// later, when the name already means the later function.
fn reads(node: Node, name: &str, text: &str) -> bool {
    let mut todo = vec![node];
    while let Some(at) = todo.pop() {
        if at.kind() == "identifier" && text_of(&at, text) == name {
            return true;
        }
        if at.kind() != "function_definition" {
            let mut cursor = at.walk();
            todo.extend(at.named_children(&mut cursor));
        }
    }
    false
}
