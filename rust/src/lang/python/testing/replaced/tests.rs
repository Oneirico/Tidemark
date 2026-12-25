//! One pass over a block answers as a look from each function did (#186).
use std::time::Duration;

use super::*;
use crate::lang::{PYTHON, parse};

/// What `replaced` says of `function`, by looking at all that follows it.
fn looked(function: Node, text: &str) -> bool {
    let Some(name) = name_of(function, text) else { return false };
    let statement = function.parent().filter(|p| p.kind() == "decorated_definition").unwrap_or(function);
    if decorators(statement).iter().any(|d| !keeps_nothing(*d, text)) {
        return false;
    }
    let mut next = statement.next_named_sibling();
    while let Some(at) = next {
        let mut unread = HashMap::from([(name, 0)]);
        read(at, text, &mut unread);
        if unread.is_empty() {
            return false;
        }
        if super::function(at).and_then(|f| name_of(f, text)) == Some(name) {
            return true;
        }
        next = at.next_named_sibling();
    }
    false
}

/// Every order of a few statements that define, read or decorate two names.
#[test]
fn every_order_of_a_few_statements_answers_as_a_look_from_each() {
    const LINES: [&str; 9] = [
        "def test_a(): pass",
        "def test_b(): test_a()",
        "@patch('x')\ndef test_a(): pass",
        "@register\ndef test_a(): pass",
        "@test_a.setter\ndef test_b(): pass",
        "suite.add(test_a)",
        "class A:\n    x = test_b\n    def test_a(self): test_b()\n    def test_a(self): pass",
        "if x:\n    def test_b(): pass",
        "# test_a",
    ];
    let mut seen = [0, 0];
    for n in 0..LINES.len().pow(4) {
        let picked = (0..4).map(|i| LINES[n / LINES.len().pow(i) % LINES.len()]);
        let text = picked.collect::<Vec<_>>().join("\n") + "\n";
        let tree = parse(&PYTHON, "test_a.py", &text, Duration::from_secs(5)).tree.unwrap();
        let quick = replaced(&tree, &text);
        each_node(&tree, |node| {
            if node.kind() == "function_definition" {
                let slow = looked(node, &text);
                assert_eq!(quick.contains(&node.id()), slow, "line {}\n{text}", node.start_position().row + 1);
                seen[usize::from(slow)] += 1;
            }
        });
    }
    assert!(seen.iter().all(|n| *n > 1000), "{seen:?}");
}
