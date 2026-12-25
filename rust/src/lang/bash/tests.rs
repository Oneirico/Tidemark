//! The forms the released Bash grammar read as syntax errors, and that the
//! patched copy reads clean (vendor/tree-sitter-bash/TIDEMARK.md).
use std::time::Duration;

use crate::lang::{BASH, parse};

const BUDGET: Duration = Duration::from_secs(5);

fn issues(text: &str) -> usize {
    let parsed = parse(&BASH, "a.sh", text, BUDGET);
    assert!(parsed.tree.is_some() && !parsed.timed_out, "{text}");
    parsed.issues.len()
}

#[test]
fn the_grammar_loads_on_this_runtime() {
    let language = super::grammar(".sh").unwrap();
    assert!(tree_sitter::Parser::new().set_language(&language).is_ok(), "ABI {}", language.abi_version());
}

#[test]
fn an_expansion_word_may_hold_parentheses_pipes_and_angle_brackets() {
    let forms = [
        "echo \"down${1:+ ($1)}\"\n",
        "ENV=\"${1:?local|cloud}\"\n",
        "echo \"${issuer:-none (${out%%|*})}\"\n",
        "echo \"${admin_host:-admin.<domain>}\"\n",
        // The same words outside double quotes.
        "echo down${1:+ ($1)}\n",
        "ENV=${1:?local|cloud}\n",
        "echo ${issuer:-none (${out%%|*})}\n",
        "echo ${admin_host:-admin.<domain>}\n",
        "echo ${3:-x>y} ${4:-a;b&c}\n",
    ];
    for form in forms {
        assert_eq!(issues(form), 0, "{form}");
    }
}

#[test]
fn a_base_may_prefix_a_variable_in_arithmetic() {
    for form in ["echo $((10#$d))\n", "x=$((10#$d + 1))\n", "x=$((16#${hex}))\n", "x=$((10#08))\n"] {
        assert_eq!(issues(form), 0, "{form}");
    }
}

#[test]
fn the_characters_still_end_a_word_outside_an_expansion() {
    // The patch must not reach commands: a pipe, a redirect, a list and a
    // subshell after an expansion are still what they were.
    for form in [
        "echo ${a:-x}|cat\n",
        "echo ${a:-x}>out\n",
        "echo ${a:-x};echo b\n",
        "f() { echo ${a:-x}; }\n",
        "{ echo a|cat; }\n",
        "(echo ${a:-x})\n",
        "echo $(echo ${a:-x})\n",
    ] {
        assert_eq!(issues(form), 0, "{form}");
    }
    let parsed = parse(&BASH, "a.sh", "echo ${a:-x}|cat\n", BUDGET);
    let tree = parsed.tree.unwrap();
    assert_eq!(tree.root_node().named_child(0).unwrap().kind(), "pipeline");
}

#[test]
fn a_broken_script_still_reports_an_error() {
    for broken in ["if true; then\n  echo a\n", "echo ${a:-x\n", "case $a in\n  x) echo;;\n", "f() {\n  echo (\n}\n"] {
        assert!(issues(broken) > 0, "{broken}");
    }
}

// A here-string after a file redirect; `bash -n` accepts it.
#[test]
fn a_here_string_may_follow_a_file_redirect() {
    for form in ["cat >f <<<x\n", "cat 2>/dev/null >f <<<\"$y\" | wc -l\n", "cat <<<x >f\n", "cat <<<x\n"] {
        assert_eq!(issues(form), 0, "{form}");
    }
    let parsed = parse(&BASH, "a.sh", "cat >f <<<x\n", BUDGET);
    let tree = parsed.tree.unwrap();
    let statement = tree.root_node().named_child(0).unwrap();
    assert_eq!(statement.kind(), "redirected_statement");
    assert_eq!(statement.named_child(2).map(|n| n.kind()), Some("herestring_redirect"));
}

// The nearest true positive: a here-string with nothing to read is still broken.
#[test]
fn a_here_string_without_a_word_is_still_an_error() {
    for broken in ["cat >f <<<\n", "cat > <<<x\n"] {
        assert!(issues(broken) > 0, "{broken}");
    }
}

// The word does not come from the next line: `bash -n` rejects each, and the
// patched copy once read `true` as the here-string.
#[test]
fn a_here_string_does_not_take_its_word_from_the_next_line() {
    for broken in ["cat >f <<<\ntrue\n", "cat <<<\ntrue\n", "cat >f <<< #x\ntrue\n"] {
        assert!(issues(broken) > 0, "{broken}");
    }
}

// The nearest false positive: blanks, a quoted word or a line continuation
// between `<<<` and its word.
#[test]
fn a_here_string_word_after_blanks_or_a_continuation_is_clean() {
    for form in ["cat >f <<< \"$y\" | wc -l\n", "cat >f <<<\t$x\n", "cat >f <<< \\\n  x\n", "cat <<<a#x\n"] {
        assert_eq!(issues(form), 0, "{form:?}");
    }
}

// `16#` then a blank is a word of its own, so the expansion after it is not
// its value; the patched copy once read `16#` and the next line as one number.
#[test]
fn a_base_prefix_takes_no_value_across_a_blank() {
    for broken in ["echo 16#\n$cmd\n", "echo $((16# $h))\n", "case 16# $h in *) :;; esac\n"] {
        assert!(issues(broken) > 0, "{broken:?}");
    }
}

// The nearest false positive: each value straight after the `#`.
#[test]
fn a_base_prefix_takes_a_value_straight_after_it() {
    let text = "echo $((10#$d)) $((16#${h})) $((16#$(x))) $((10#$d + 1))\n";
    assert_eq!(issues(text), 0);
    let sexp = parse(&BASH, "a.sh", text, BUDGET).tree.unwrap().root_node().to_sexp();
    assert_eq!(sexp.matches("(number (").count(), 4, "{sexp}");
}

// Offsets, patterns and tests that Bash accepts (#174).
#[test]
fn an_offset_may_be_a_variable() {
    for form in
        ["echo \"${1:$i:1}\"\n", "echo ${d:$off}\n", "echo ${d: $off}\n", "echo ${d:$i:$n}\n", "echo ${d:$i-1}\n"]
    {
        assert_eq!(issues(form), 0, "{form}");
    }
    for broken in ["echo ${1:\n", "echo ${1:$i\n", "echo \"${1:$i:\"\n"] {
        assert!(issues(broken) > 0, "{broken}");
    }
}

#[test]
fn a_removed_pattern_may_hold_a_closing_bracket() {
    for form in ["echo \"${X%]}\"\n", "echo ${X#*]}\n", "echo ${X%\\]}\n", "echo ${X%[0-9]]}\n", "echo ${X[1]%]}\n"] {
        assert_eq!(issues(form), 0, "{form}");
    }
    for broken in ["echo ${X%]\n", "echo \"${X%]\"\n", "echo ${X#*]\n"] {
        assert!(issues(broken) > 0, "{broken}");
    }
}

#[test]
fn a_case_pattern_may_go_on_with_a_path_after_a_quoted_part() {
    for form in ["*\"$b\"/*", "x|*\"$b\"/c/*", "*/\"$b\"/c.yml|y", "*${b}/*", "*\"$b\"/a\\ b"] {
        assert_eq!(issues(&format!("case \"$a\" in {form}) echo;; esac\n")), 0, "{form}");
    }
    // No `)`, two words, a pattern cut short, a group left open.
    for broken in ["*\"$b\"/* echo;; esac", "*\"$b\"/* x) echo;; esac", "*\"$b\"/\\", "@(a|\"$b\"/c) echo;; esac"] {
        assert!(issues(&format!("case \"$a\" in {broken}\n")) > 0, "{broken}");
    }
}

#[test]
fn a_for_without_in_needs_nothing_before_do() {
    for form in ["for o do echo; done\n", "for o\ndo echo; done\n", "for o; do echo; done\n", "for do do echo; done\n"]
    {
        assert_eq!(issues(form), 0, "{form}");
    }
    for broken in ["for o echo; done\n", "for o do echo\n", "for o in a b do echo; done\n"] {
        assert!(issues(broken) > 0, "{broken}");
    }
}

#[test]
fn a_lone_hyphen_is_a_word_in_a_test() {
    assert_eq!(issues("[ \"$s\" = - ] || echo\n"), 0);
    let tree = parse(&BASH, "a.sh", "[ \"$s\" = - ]\n", BUDGET).tree.unwrap();
    let sexp = tree.root_node().to_sexp();
    assert!(sexp.contains("right: (word)"), "{sexp}");
    for broken in ["[ \"$s\" = ]\n", "[ \"$s\" = -\n", "echo $((a = -))\n"] {
        assert!(issues(broken) > 0, "{broken}");
    }
}

// The scanner reads to the end of what it is given once, whatever that is.
#[test]
fn unclosed_forms_repeated_do_not_hang_the_scanner() {
    for piece in ["*\"$b\"/", "${X%]", "${1:$i", "for o do ", "case a in *\"b\"/\\", "[ a = - "] {
        let parsed = parse(&BASH, "a.sh", &piece.repeat(2000), Duration::from_secs(20));
        assert!(!parsed.timed_out, "{piece}");
    }
}
