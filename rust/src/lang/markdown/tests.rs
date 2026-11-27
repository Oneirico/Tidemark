use super::*;

fn kinds(doc: &Document) -> Vec<Kind> {
    doc.blocks.iter().map(|b| b.kind.clone()).collect()
}

fn heading(level: u8) -> Kind {
    Kind::Heading { level }
}

#[test]
fn headings_atx_and_setext_with_their_lines() {
    let doc = read("# Title #\n\nIntro\ntext\n=====\n\n## Two ##\n#nospace\n####### seven\n");
    let h: Vec<(&str, u8, u32, u32)> = doc
        .headings()
        .map(|b| match b.kind {
            Kind::Heading { level } => (b.text.as_str(), level, b.lines.start, b.lines.end),
            _ => unreachable!(),
        })
        .collect();
    assert_eq!(h, vec![("Title", 1, 1, 1), ("Intro text", 1, 3, 5), ("Two", 2, 7, 7)]);
    // The nearest non-headings: no space after `#`, and seven of them.
    let last = doc.blocks.last().unwrap();
    assert_eq!((last.kind.clone(), last.text.as_str()), (Kind::Paragraph, "#nospace\n####### seven"));
}

#[test]
fn a_heading_inside_a_fence_is_code_and_an_unclosed_fence_says_so() {
    let doc = read("```rust\n# not a heading\n[x](y)\n```\n\n~~~~\nopen\n");
    assert_eq!(doc.headings().count(), 0);
    assert_eq!(doc.links().count(), 0);
    let code: Vec<(&Kind, &str)> = doc.blocks.iter().map(|b| (&b.kind, b.text.as_str())).collect();
    assert_eq!(
        code,
        vec![
            (&Kind::Code { info: Some("rust".into()), closed: true }, "# not a heading\n[x](y)"),
            (&Kind::Code { info: Some(String::new()), closed: false }, "open"),
        ]
    );
    // A shorter run, or the other character, does not close a fence.
    let doc = read("````\n```\n~~~~\n````\nafter");
    assert_eq!(doc.blocks.first().map(|b| b.text.as_str()), Some("```\n~~~~"));
    assert_eq!(doc.blocks.len(), 2);
    // A backtick in a backtick fence's info is a code span, not a fence.
    assert_eq!(kinds(&read("``` a`b\n")), vec![Kind::Paragraph]);
}

#[test]
fn indented_code_after_a_blank_line_but_not_inside_a_list() {
    let doc = read("text\n    still text\n\n    code\n\n    more\n\n- item\n\n    item's paragraph\n");
    assert_eq!(
        kinds(&doc),
        vec![Kind::Paragraph, Kind::Code { info: None, closed: true }, Kind::Item { task: None }, Kind::Paragraph]
    );
    assert_eq!(doc.blocks.get(1).map(|b| b.text.as_str()), Some("code\n\nmore"));
}

#[test]
fn front_matter_only_at_the_top_and_only_when_closed() {
    let doc = read("---\nstatus: \"accepted\"\ndate: 2026-01-02\ntags:\n  - a\n  - b\n# comment\n---\n# ADR\n");
    let front = doc.front_matter.clone().unwrap();
    assert_eq!(front.lines, Lines { start: 1, end: 8 });
    let pairs: Vec<(&str, &str, u32)> =
        front.fields.iter().map(|f| (f.key.as_str(), f.value.as_str(), f.line)).collect();
    assert_eq!(pairs, vec![("status", "accepted", 2), ("date", "2026-01-02", 3), ("tags", "- a\n- b", 4)]);
    assert_eq!(doc.blocks.first().map(|b| b.lines.start), Some(9));
    // Unclosed, it is a thematic break; lower down, `---` is a break too.
    assert_eq!(read("---\nstatus: x\n").front_matter, None);
    assert_eq!(kinds(&read("x\n\n---\na: b\n---\n")), vec![Kind::Paragraph, Kind::Break, heading(2)]);
}

#[test]
fn labelled_lines_are_fields_and_bold_prose_is_not() {
    let doc = read("**Status:** Proposed\n**Date**: 2026-11-26\n\n- __Owner:__ someone\n\n**Bold** words follow\n");
    let fields: Vec<(String, String, u32)> = doc.fields().into_iter().map(|f| (f.key, f.value, f.line)).collect();
    assert_eq!(
        fields,
        vec![
            ("Status".into(), "Proposed".into(), 1),
            ("Date".into(), "2026-11-26".into(), 2),
            ("Owner".into(), "someone".into(), 4)
        ]
    );
    assert_eq!(doc.field("status").map(|f| f.value), Some("Proposed".into()));
    assert_eq!(doc.field("Bold"), None);
}

#[test]
fn links_of_every_form_with_their_lines() {
    let text = "See [the ADR](../arch/adr-0001.md#2-decision \"title\") and\n\
                ![logo](img/logo.png), [ref][r], [Shortcut], <https://example.org/x>.\n\
                [![badge](b.svg)](https://ci/x)\n\n[r]: <a b.md>\n[shortcut]: s.md 'T'\n";
    let doc = read(text);
    let links: Vec<(&str, &str, u32, bool)> =
        doc.links().map(|l| (l.text.as_str(), l.target.as_str(), l.line, l.image)).collect();
    assert_eq!(
        links,
        vec![
            ("the ADR", "../arch/adr-0001.md#2-decision", 1, false),
            ("logo", "img/logo.png", 2, true),
            ("ref", "a b.md", 2, false),
            ("Shortcut", "s.md", 2, false),
            ("https://example.org/x", "https://example.org/x", 2, false),
            ("badge", "https://ci/x", 3, false),
            ("badge", "b.svg", 3, true),
            ("r", "a b.md", 5, false),
            ("shortcut", "s.md", 6, false),
        ]
    );
    assert_eq!(doc.blocks.last().map(|b| b.kind.clone()), Some(Kind::Definitions));
}

#[test]
fn what_only_looks_like_a_link_is_not_one() {
    let doc = read("`[x](y)` and \\[a](b) and [undefined] and [ ] box and a < b > c and <div>\n");
    assert_eq!(doc.links().count(), 0);
    let code: Vec<&str> = doc.blocks.iter().flat_map(|b| b.code.iter().map(|c| c.text.as_str())).collect();
    assert_eq!(code, vec!["[x](y)"]);
    // A bracket left open is text, whatever follows.
    assert_eq!(read("[never closed (x)\n").links().count(), 0);
    assert_eq!(read("[a](no close\n").links().count(), 0);
}

#[test]
fn code_spans_and_plain_text() {
    let doc = read("Run `` a`b `` then `cargo test`\nin *the* __crate__ `rust/` dir_name.\n");
    let block = doc.blocks.first().unwrap();
    let code: Vec<(&str, u32)> = block.code.iter().map(|c| (c.text.as_str(), c.line)).collect();
    assert_eq!(code, vec![("a`b", 1), ("cargo test", 1), ("rust/", 2)]);
    assert_eq!(block.plain, "Run a`b then cargo test\nin the crate rust/ dir_name.");
    assert_eq!(plain("[**Bold** link](x) \\*kept\\*"), "Bold link *kept*");
    // An unmatched backtick run is text.
    assert_eq!(plain("a ``b` c"), "a ``b` c");
}

#[test]
fn items_with_tasks_quotes_and_comments() {
    let doc = read(
        "- [ ] 1.1 open task\n  wrapped\n- [x] done\n* plain\n  1. nested\n\n> quoted\nlazy\n\n<!-- hidden\n# not heading -->\n",
    );
    assert_eq!(
        kinds(&doc),
        vec![
            Kind::Item { task: Some(false) },
            Kind::Item { task: Some(true) },
            Kind::Item { task: None },
            Kind::Item { task: None },
            Kind::Quote,
            Kind::Html
        ]
    );
    assert_eq!(doc.blocks.first().map(|b| (b.text.as_str(), b.lines.end)), Some(("1.1 open task\nwrapped", 2)));
    assert_eq!(doc.blocks.get(4).map(|b| b.text.as_str()), Some("quoted\nlazy"));
    assert_eq!(doc.headings().count(), 0);
}

#[test]
fn a_wrapped_number_does_not_start_a_list() {
    assert_eq!(kinds(&read("It was\n1986. A year\n")), vec![Kind::Paragraph]);
    assert_eq!(kinds(&read("Steps:\n1. first\n")), vec![Kind::Paragraph, Kind::Item { task: None }]);
    assert_eq!(kinds(&read("1986. A year\n")), vec![Kind::Item { task: None }]);
}

#[test]
fn sections_end_at_the_next_heading_of_their_level() {
    let doc = read("# A\np\n## B\nq\n### C\n## D\n# E\n");
    let s: Vec<(usize, usize)> = doc.sections().into_iter().map(|s| (s.heading, s.end)).collect();
    assert_eq!(s, vec![(0, 6), (2, 5), (4, 5), (5, 6), (6, 7)]);
}

#[test]
fn crlf_a_byte_order_mark_and_odd_bytes_read_without_panic() {
    let doc = read("\u{feff}# T\r\n\r\ntext [é](ü.md)\r\n");
    assert_eq!(doc.headings().next().map(|h| h.text.as_str()), Some("T"));
    assert_eq!(doc.links().next().map(|l| l.target.as_str()), Some("ü.md"));
    for odd in ["", "\n", "[", "`", "![", "<", "\\", "](", "[]()", "- [", "---", "***", "\t\t```", "é`", "_x_", "#"] {
        let _ = read(odd);
    }
}

#[test]
fn a_paragraph_of_unmatched_brackets_is_still_fast() {
    let text = "[".repeat(200_000) + &"`".repeat(50_000);
    let start = std::time::Instant::now();
    let doc = read(&text);
    assert_eq!(doc.blocks.len(), 1);
    assert!(start.elapsed() < std::time::Duration::from_secs(5), "{:?}", start.elapsed());
}
