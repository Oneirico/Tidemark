use super::*;

/// `first line–last line: text` of each command over several lines, spaces collapsed.
fn read(text: &str, dialect: Dialect) -> Vec<String> {
    let flat = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let rows = |c: &Command| c.rows.iter().map(usize::to_string).collect::<Vec<_>>().join(",");
    commands(text, dialect).iter().map(|c| format!("{}: {}", rows(c), flat(&c.text))).collect()
}

fn posix(text: &str) -> Vec<String> {
    read(text, Dialect::Posix)
}

const NONE: [&str; 0] = [];

#[test]
fn a_backslash_or_an_open_operator_continues_a_command() {
    assert_eq!(posix("a \\\n  b\nc"), ["0,1: a b"]);
    assert_eq!(posix("a |\n  b"), ["0,1: a | b"]);
    assert_eq!(posix("a ||\n  b"), ["0,1: a || b"]);
    assert_eq!(posix("a &&\n\n  # why\n  b"), ["0,1,2,3: a && b"]);
    assert_eq!(posix("a \\\r\n  | b \\\r\n  -c\r\n"), ["0,1,2: a | b -c"]);
    assert_eq!(posix("a | # fetched\n  b"), ["0,1: a | b"]);
    assert_eq!(posix("a#b |\n  c"), ["0,1: a#b | c"]);
    assert_eq!(posix("x=$(a |\n  b)"), ["0,1: x=$(a | b)"]);
}

#[test]
fn what_is_no_operator_continues_nothing() {
    for text in [
        "a\nb",
        "a &\nb",
        "a \\|\nb",
        "a \\\\\nb",
        "a \\ \nb",
        "# a |\nb",
        "# a \\\nb",
        "echo 'a |\nb'",
        "echo \"a |\nb\"",
        "echo 'a \\\nb'",
        "cat <<EOF\na |\nb \\\nc\nEOF\nd",
        "cat <<-'EOF'\na |\nb\n\tEOF",
    ] {
        assert_eq!(posix(text), NONE, "{text}");
    }
    // A `\` ends at the comment after it.
    assert_eq!(posix("a \\\n # why\n | b"), ["0,1: a"]);
}

#[test]
fn a_heredocs_body_stands_between_the_lines_of_its_command() {
    let found = commands("cat <<EOF |\n x |\nEOF\n sh", Dialect::Posix);
    assert_eq!((found[0].rows.clone(), found.len()), (vec![0, 3], 1));
    assert_eq!(found[0].row(found[0].text.find("sh").unwrap()), 3);
    // `<<<` opens none, nor does one never closed.
    assert_eq!(posix("a <<< EOF |\n b\nEOF"), ["0,1: a <<< EOF | b"]);
    assert_eq!(posix("a \"<<EOF\" |\n b\nEOF"), ["0,1: a \"<<EOF\" | b"]);
    assert_eq!(posix("a << b |\n c"), ["0,1: a << b | c"]);
}

#[test]
fn quoted_text_is_masked_and_a_substitution_in_it_is_not() {
    let found = commands("a \"b|\u{e9} $(c d) e\" 'f|' \\\n g", Dialect::Posix);
    assert_eq!(found[0].code, "a \"_____$(c d)__\" '__'  g");
    assert_eq!(found[0].code.len(), found[0].text.len());
}

#[test]
fn powershell_continues_by_a_backtick_or_a_pipe_on_either_side() {
    assert_eq!(read("a `\n  | b", Dialect::PowerShell), ["0,1: a | b"]);
    assert_eq!(read("a |\n  b", Dialect::PowerShell), ["0,1: a | b"]);
    assert_eq!(read("a\n  | b", Dialect::PowerShell), ["0,1: a | b"]);
    assert_eq!(read("a \\\n  b", Dialect::PowerShell), NONE);
    assert_eq!(posix("a\n  | b"), NONE);
}

#[test]
fn a_file_is_a_shells_by_its_name_or_its_first_line() {
    for (rel, text, of) in [
        ("s/x.sh", "", Some(Dialect::Posix)),
        ("s/x.PS1", "", Some(Dialect::PowerShell)),
        ("s/Dockerfile", "", Some(Dialect::Posix)),
        ("s/dockerfile.dev", "", Some(Dialect::Posix)),
        ("s/install", "#!/usr/bin/env bash\n", Some(Dialect::Posix)),
        ("s/install", "a |\n", None),
        ("s/x.py", "#!/bin/sh\n", None),
    ] {
        assert!(dialect(rel, text) == of, "{rel}");
    }
}
