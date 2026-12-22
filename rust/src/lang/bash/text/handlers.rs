//! Shell's error handlers (see ../../text.rs, `Text::handler`, #135). A
//! script has no `catch`: a failure is an exit status, stopped by `set -e`
//! or answered by `||`. What throws one away:
//!
//! - `step || true` (or `|| :`) after a step whose failure matters: a build,
//!   a test run, an install, a deploy, a `cd`. A probe's failure is its
//!   answer (`command -v`, `grep -q`, `diff`), and a cleanup's is harmless
//!   (`rm -f`, `kill`), so only the steps in `STEPS` are counted, and only a
//!   step on its own: in a condition, a substitution (`v=$(… || true)`, an
//!   empty value the script then checks), a pipeline or an `&&` chain the
//!   status means something else;
//! - `set +e` at the top level after errexit was set, never set again and with
//!   no `$?` read after it: every later failure goes on unseen;
//! - an `ERR` trap that only logs, in a script without errexit: the failure is
//!   printed and the script goes on as if it had not happened.
//!
//! A comment on the line, or on the line just above or below, states the
//! intent to swallow (or what the script does next), and then it is not a
//! finding (the issue's rule for shell: only where the intent is not
//! stated), rather than one a step lower.
use tree_sitter::Node;

use crate::lang::modules::inside as within;
use crate::lang::text::{Fault, Handler, Level, key_of};
use crate::lang::text_of;

/// A command and the subcommands whose failure matters; empty: any.
type Step = (&'static [&'static str], &'static [&'static str]);

static STEPS: &[Step] = &[
    (&["npm", "pnpm", "yarn", "bun"], &["install", "ci", "test", "run", "publish", "build"]),
    (&["cargo"], &["build", "test", "check", "clippy", "install", "publish"]),
    (&["go"], &["build", "test", "vet", "install"]),
    (&["make", "pytest", "tox", "nox", "cd", "rsync", "scp"], &[]),
    (&["pip", "pip3", "apt-get", "apt", "yum", "dnf", "apk", "brew"], &["install"]),
    (&["docker", "podman"], &["build", "push"]),
    (&["kubectl"], &["apply", "create", "replace", "rollout"]),
    (&["helm"], &["install", "upgrade"]),
    (&["terraform", "tofu"], &["init", "plan", "apply"]),
    (&["git"], &["push", "clone"]),
];

pub(super) fn handler(node: &Node, text: &str) -> Option<Handler> {
    let (message, key) = match node.kind() {
        "list" => or_true(node, text)?,
        "command" => match text_of(&node.child_by_field_name("name")?, text) {
            "set" => (set_plus_e(node, text)?, text_of(node, text).to_owned()),
            "trap" => (trap_only_logs(node, text)?, text_of(node, text).to_owned()),
            _ => return None,
        },
        _ => return None,
    };
    if stated(node, text) {
        return None;
    }
    Some(Handler {
        fault: Fault::Swallowed,
        level: Level::Medium,
        message,
        key: key_of(&key),
        row: node.start_position().row,
        why: (node.start_byte(), node.end_byte()),
    })
}

/// `step || true`: its message and key.
fn or_true(node: &Node, text: &str) -> Option<(String, String)> {
    let (left, right) = (node.named_child(0)?, node.named_child(1)?);
    let op = node.child(1).map(|o| o.kind());
    let right_name = right.child_by_field_name("name").map(|n| text_of(&n, text));
    if node.named_child_count() != 2 || op != Some("||") || right.named_child_count() != 1 {
        return None;
    }
    if !matches!(right_name, Some("true" | ":")) {
        return None;
    }
    let command = match left.kind() {
        "redirected_statement" => left.child_by_field_name("body").filter(|b| b.kind() == "command")?,
        "command" => left,
        _ => return None,
    };
    let name = text_of(&command.child_by_field_name("name")?, text);
    if !matters(&command, name, text) || in_condition(node) || within(node, SUBSTITUTIONS) {
        return None;
    }
    let message = format!(
        "`|| {}` swallows the failure of `{name}`: the script goes on as if it had passed",
        text_of(&right, text)
    );
    Some((message, text_of(node, text).to_owned()))
}

const SUBSTITUTIONS: &[&str] = &["command_substitution", "process_substitution"];

/// Whether `command`, named `name`, is a step in `STEPS`.
fn matters(command: &Node, name: &str, text: &str) -> bool {
    let mut cursor = command.walk();
    let args: Vec<&str> = command.children_by_field_name("argument", &mut cursor).map(|a| text_of(&a, text)).collect();
    let sub = args.iter().find(|a| !a.starts_with('-'));
    STEPS.iter().any(|(names, subs)| {
        names.contains(&name)
            && match sub {
                Some(sub) => subs.is_empty() || subs.contains(sub),
                None => subs.is_empty(),
            }
    }) && !(name == "make" && args.iter().any(|a| a.contains("clean")))
}

/// Inside the condition of an `if`, an `elif` or a loop: before its `then`
/// or its body.
fn in_condition(node: &Node) -> bool {
    let mut at = node.parent();
    while let Some(parent) = at {
        let body = match parent.kind() {
            "if_statement" | "elif_clause" => {
                let mut cursor = parent.walk();
                let then = parent.children(&mut cursor).find(|c| c.kind() == "then");
                then.map(|t| t.start_byte())
            }
            "while_statement" | "until_statement" => parent.child_by_field_name("body").map(|b| b.start_byte()),
            _ => None,
        };
        if body.is_some_and(|b| node.end_byte() <= b) {
            return true;
        }
        at = parent.parent();
    }
    false
}

/// `set +e` or `set +o errexit` at the top level, after errexit was set,
/// never set again, and with no `$?` read after it.
fn set_plus_e(node: &Node, text: &str) -> Option<String> {
    if node.parent().map(|p| p.kind()) != Some("program") || errexit(node, text) != Some(false) {
        return None;
    }
    let root = node.parent()?;
    let before = |n: &Node| n.end_byte() <= node.start_byte();
    let set_before = shebang_errexit(&root, text) || any_below(&root, |n| before(n) && errexit(n, text) == Some(true));
    let after = |n: &Node| n.start_byte() >= node.end_byte();
    let restored = any_below(&root, |n| {
        after(n) && (errexit(n, text) == Some(true) || (n.kind() == "special_variable_name" && text_of(n, text) == "?"))
    });
    (set_before && !restored)
        .then(|| "`set +e` turns errexit off for the rest of the script: every later failure goes on unseen".to_owned())
}

/// A `trap '…' ERR` whose action only prints, in a script without errexit.
fn trap_only_logs(node: &Node, text: &str) -> Option<String> {
    let mut cursor = node.walk();
    let args: Vec<Node> = node.children_by_field_name("argument", &mut cursor).collect();
    let (action, signals) = args.split_first()?;
    if !signals.iter().any(|s| text_of(s, text) == "ERR") || !matches!(action.kind(), "raw_string" | "string") {
        return None;
    }
    let body = text_of(action, text).trim_matches(['\'', '"']).replace("&&", ";").replace("||", ";");
    let logs = body.split([';', '\n']).map(str::trim).filter(|s| !s.is_empty()).all(|s| {
        let word = s.split_whitespace().next().unwrap_or_default();
        matches!(word, "echo" | "printf" | "logger") || word.starts_with(">&")
    });
    let root = node.parent().filter(|p| p.kind() == "program")?;
    let errexit_set = shebang_errexit(&root, text) || any_below(&root, |n| errexit(n, text) == Some(true));
    (logs && !errexit_set)
        .then(|| "the `ERR` trap only logs: without errexit the script goes on after the failure".to_owned())
}

/// For a `set` command: `Some(true)` when it turns errexit on (`-e`, `-eu`,
/// `-o errexit`), `Some(false)` when off (`+e`, `+o errexit`).
fn errexit(node: &Node, text: &str) -> Option<bool> {
    if node.kind() != "command" || node.child_by_field_name("name").map(|n| text_of(&n, text)) != Some("set") {
        return None;
    }
    let mut cursor = node.walk();
    let args: Vec<&str> = node.children_by_field_name("argument", &mut cursor).map(|a| text_of(&a, text)).collect();
    let mut found = None;
    for (i, arg) in args.iter().enumerate() {
        let Some(sign) = arg.chars().next().filter(|c| matches!(c, '-' | '+')) else { continue };
        let flags = arg.get(1..).unwrap_or_default();
        let named = flags.ends_with('o') && args.get(i + 1) == Some(&"errexit");
        if (flags.chars().all(|c| c.is_ascii_alphabetic()) && flags.contains('e')) || named {
            found = Some(sign == '-');
        }
    }
    found
}

/// `#!/bin/bash -e`.
fn shebang_errexit(root: &Node, text: &str) -> bool {
    let first = root.named_child(0).filter(|c| c.kind() == "comment" && c.start_byte() == 0);
    first.map(|c| text_of(&c, text)).is_some_and(|line| {
        line.starts_with("#!")
            && line.split_whitespace().skip(1).any(|w| w.starts_with('-') && w.contains('e') && !w.starts_with("--"))
    })
}

/// Whether any node below `root` holds `test`.
fn any_below(root: &Node, mut test: impl FnMut(&Node) -> bool) -> bool {
    let mut cursor = root.walk();
    loop {
        if test(&cursor.node()) {
            return true;
        }
        if cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() || cursor.node() == *root {
                return false;
            }
        }
    }
}

/// A comment on the statement's line, or alone on the line just above or
/// below it (not the shebang): the reason, or what the script does next.
fn stated(node: &Node, text: &str) -> bool {
    let mut statement = *node;
    while let Some(p) = statement.parent().filter(|p| matches!(p.kind(), "list" | "redirected_statement" | "pipeline"))
    {
        statement = p;
    }
    let (first, last) = (statement.start_position().row, statement.end_position().row);
    let next = statement.next_named_sibling().filter(|c| c.kind() == "comment");
    let below = next.is_some_and(|c| c.start_position().row <= last.saturating_add(1));
    let above = statement.prev_named_sibling().filter(|c| {
        c.kind() == "comment"
            && c.end_position().row.saturating_add(1) == first
            && !(c.start_byte() == 0 && text_of(c, text).starts_with("#!"))
    });
    below || above.is_some()
}
