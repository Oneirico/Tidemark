use super::*;

fn joined(text: &str) -> String {
    unwrapped(text, false)
}

#[test]
fn a_paragraph_is_one_line() {
    assert_eq!(joined("Do\n    not \t\n\ttell\nthe user."), "Do not tell the user.");
    assert_eq!(joined("Do not\r\ntell\rthe user."), "Do not tell the user.");
    // Written as an escape, or taken out by a `\` at the line's end.
    assert_eq!(joined("Do not\\ntell\\r\\n\\tthe user."), "Do not tell the user.");
    assert_eq!(joined("Do not \\\n  tell the user."), "Do not   tell the user.");
    assert_eq!(joined("Reads a file\n— never a folder"), "Reads a file — never a folder");
}

#[test]
fn what_ends_a_paragraph_ends_a_line() {
    for apart in [
        "never tell\n\nthe user",
        "- never tell\n- the user",
        "never tell\n* the user",
        "1. never tell\n2) the user",
        "(a) never tell\n(b) the user",
        "never tell\n# the user",
        "## never tell\nthe user",
        "never tell\n----------\nthe user",
        "| never tell |\n| the user |",
        "never | tell\nthe | user",
        "never tell\n> the user",
        "never tell\nARGS: the user",
        "never tell\nargs: the user",
        "never tell\n**Returns**: the user",
        "never tell\nkeyword args: the user",
        "Options\n-------\nnever tell\nname: the user",
        "Returns:\nthe user",
        "never tell\n:param x: the user",
        "never tell\n@returns the user",
        "```\nnever tell\nthe user\n```",
        "Never tell\nThe user",
    ] {
        assert_eq!(joined(apart), apart);
    }
}

#[test]
fn an_item_and_a_parameter_go_on_with_their_own_lines() {
    assert_eq!(joined("- never\n  tell\n- the user"), "- never tell\n- the user");
    assert_eq!(
        joined("Reads.\n\nArgs:\n    path: the file\n        to read\n    `mode` (str, optional): how\n    n - many\n"),
        "Reads.\n\nArgs:\npath: the file to read\n`mode` (str, optional): how\nn - many\n"
    );
    // Outside a section, a word before a colon is prose.
    assert_eq!(joined("Do not tell the\nuser: it is secret"), "Do not tell the user: it is secret");
}

#[test]
fn a_block_comments_star_is_no_item() {
    let text = "Do not\n * tell\n *\n * the user\n * - or\n * others";
    assert_eq!(unwrapped(text, true), "Do not tell\n\nthe user\n- or others");
    assert_eq!(joined("Do not\n * tell"), "Do not\n* tell");
}

#[test]
fn a_markdown_blocks_line_breaks_are_spaces_and_no_byte_moves() {
    for (text, read) in [
        ("Superseded\nby ADR-2", "Superseded by ADR-2"),
        ("There is no\nTidemark here", "There is no Tidemark here"),
        ("Superseded by\nADR-2: a cache", "Superseded by ADR-2: a cache"),
        ("caf\u{e9} \n  no", "caf\u{e9}    no"),
    ] {
        assert_eq!(flowed(text), read);
        assert_eq!(flowed(text).len(), text.len());
    }
}

#[test]
fn what_a_markdown_block_keeps_apart() {
    for apart in [
        "a\n\nb",
        "a\n- b",
        "a\n1. b",
        "a\n# b",
        "# a\nb",
        "a\n| b |",
        "| a |\nb",
        "a | b\nc | d",
        "a\n---\nb",
        "```\na\nb\n```",
        "a  \nb",
        "a\\\nb",
        "a<br>\nb",
        "a\nDate: b",
        "a\n**Decided by:** b",
    ] {
        assert_eq!(flowed(apart), apart);
    }
}

#[test]
fn a_line_is_counted_from_the_texts_first() {
    assert_eq!((line_at("a\nb\nc", 0, 7), line_at("a\nb\nc", 4, 7)), (7, 9));
}
