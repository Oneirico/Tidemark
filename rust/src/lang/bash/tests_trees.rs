//! Scripts the released grammar read without an error but not as Bash does, so
//! that a command was missing from the tree (#192), and one that could end the
//! process (#189). What is looked at is the commands, not the errors.
use std::time::Duration;

use crate::lang::text::each_node;
use crate::lang::{BASH, parse, text_of};

/// The commands of a script that parses clean, by name, in order.
fn commands(text: &str) -> Vec<String> {
    let parsed = parse(&BASH, "a.sh", text, Duration::from_secs(5));
    assert_eq!(parsed.issues.len(), 0, "{text}");
    let tree = parsed.tree.unwrap();
    let mut names = Vec::new();
    each_node(&tree, |node| {
        if node.kind() == "command_name" {
            names.push((node.start_byte(), text_of(&node, text).to_string()));
        }
    });
    names.sort();
    names.into_iter().map(|(_, name)| name).collect()
}

/// What the script's own statements are.
fn kinds(text: &str) -> Vec<String> {
    let tree = parse(&BASH, "a.sh", text, Duration::from_secs(5)).tree.unwrap();
    let root = tree.root_node();
    let mut cursor = root.walk();
    root.named_children(&mut cursor).map(|n| n.kind().to_string()).collect()
}

#[test]
fn the_line_after_a_long_pipeline_is_not_part_of_it() {
    for next in ["eval \"$q\" && d", "eval x 2>/dev/null; d", "eval <<X\nx\nX\nd", "eval || d"] {
        assert_eq!(commands(&format!("a | b x | c -1\n{next}\n")), ["a", "b", "c", "eval", "d"], "{next}");
    }
    // Two stages, a pipeline that goes on over lines, one that ends in a list.
    assert_eq!(commands("a | b\neval x && d\n"), ["a", "b", "eval", "d"]);
    assert_eq!(commands("a |\n b |\n c x \\\n y 2>&1\nd\n"), ["a", "b", "c", "d"]);
    assert_eq!(commands("a | b | c || d\n"), ["a", "b", "c", "d"]);
}

#[test]
fn a_keyword_after_a_long_pipeline_is_not_a_command() {
    // The `elif` and its `then` were: the branch, and its complexity, were lost.
    let text = "if x; then\n  a | b | c\nelif z >f 2>&1; then\n  w\nfi\n";
    assert_eq!(commands(text), ["x", "a", "b", "c", "z", "w"]);
    assert_eq!(commands("a=1 b=2\nif z; then w; fi\n"), ["z", "w"]);
}

#[test]
fn the_line_after_two_assignments_is_not_run_with_them() {
    assert_eq!(commands("a=$1 b=$2\nwhile x; do y; done\n"), ["x", "y"]);
    assert_eq!(kinds("a=1 b=2\nls\n"), ["variable_assignments", "command"]);
    // On one line, or one that goes on, they are the command's environment.
    assert_eq!(kinds("a=1 b=2 ls\n"), ["command"]);
    assert_eq!(kinds("a=1 b=2 \\\n  ls\n"), ["command"]);
}

#[test]
fn a_heredoc_ends_at_a_line_that_is_its_delimiter() {
    for body in ["PYTHON = 2", "PY;", "PY y", "PYPY", "P", "$x PY", "PY $x"] {
        assert_eq!(commands(&format!("cat <<PY\n{body}\nPY\nls\n")), ["cat", "ls"], "{body}");
        assert_eq!(commands(&format!("cat <<'PY'\nx\n{body}\nPY\nls\n")), ["cat", "ls"], "{body}");
    }
    for text in [
        "cat <<E\nE\nls\n",
        "cat <<-E\n\tx\n\tE\nls\n",
        "cat <<E\r\na\r\nE\r\nls\r\n",
        "x=$(cat <<E\na\nE\n)\nls\n",
        "x=$(cat <<E\na\nE)\nls\n",
        "x=`cat <<E\na\nE`\nls\n",
    ] {
        assert_eq!(commands(text), ["cat", "ls"], "{text}");
    }
    assert_eq!(commands("cat <<E\na\nE"), ["cat"]);
}

#[test]
fn a_heredoc_delimiter_may_be_any_character() {
    // `\u{141}` cut to a byte is an `A`; `\u{100}` is a zero.
    for (end, near) in [("é", "è"), ("A", "\u{141}"), ("\u{100}", "x"), ("終わり", "終わ"), ("\u{31860}", "\u{31861}")]
    {
        assert_eq!(commands(&format!("cat <<{end}\n{near}\n{end}\nls\n")), ["cat", "ls"], "{end}");
    }
}

/// On Linux the released scanner looked such a character up in a table of 256
/// and could end the process. macOS allows it: CI is where this can fail.
#[test]
fn any_character_after_a_brace_is_read() {
    for text in ["{\u{31860}", "{1\u{31860}..2}", "{1..\u{31860}}", "echo {\u{10FFFF}..3}\n", "echo {1..\u{e9}}\n"] {
        assert!(parse(&BASH, "a.sh", text, Duration::from_secs(5)).tree.is_some(), "{text}");
    }
    assert_eq!(commands("echo {1..3}\n"), ["echo"]);
}

#[test]
fn a_test_does_not_run_on_over_the_lines_after_it() {
    let text = "[ \"$r\" -eq 0 ] && a >f\nls\n[ \"$b\" ] && c\n";
    assert_eq!(commands(text), ["a", "ls", "c"]);
    assert_eq!(kinds(text), ["redirected_statement", "command", "list"]);
    // A redirect in a test is still one.
    assert_eq!(commands("[ ! command -v go &>/dev/null ] && ls\n"), ["command", "ls"]);
    assert_eq!(kinds("[ \"$a\" -gt 0 2>/dev/null ]\n"), ["test_command"]);
}
