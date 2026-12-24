use std::time::{Duration, Instant};

use super::*;

/// Each block, as `s` (style) or `j` (script) and what it holds.
fn held(text: &str, markup: Markup) -> Vec<String> {
    let of = |b: &Block| format!("{}:{}", if b.script { "j" } else { "s" }, &text[b.body.clone()]);
    blocks(text, markup).iter().map(of).collect()
}

#[test]
fn a_block_says_where_its_tag_attributes_and_body_are() {
    let text = "<p>\n<script lang=\"ts\" a='>'>x</SCRIPT >";
    let [block] = &blocks(text, Markup::Page)[..] else { panic!("one block") };
    assert_eq!((block.open, block.script, &text[block.body.clone()]), (4, true, "x"));
    assert_eq!(&text[block.attributes.clone()], " lang=\"ts\" a='>'>");
    assert_eq!(held("<script src=\"a.js\" /><scripts>1</scripts><style>2", Markup::Page), ["j:", "s:2"]);
}

#[test]
fn what_code_in_the_markup_quotes_is_no_block() {
    for quoted in [
        "<p title=\"<script>1</script>\">",
        "<p x={`<script>1</script>`} />",
        "<!-- <script>1</script> -->",
        "{'<script>1</script>'}",
        "{\"it's <script>1</script>\"}",
        "{`a ${on ? `<script>1</script>` : ''} <script>1</script>`}",
        "{/* <script>1</script> */}",
        "{ // <script>1</script>\n}",
        "<p on={() => {\n// don't\nreturn '<script>1</script>' }}>",
        "{/[`{]\\//.test(a)}{'<script>1</script>'}",
    ] {
        for markup in [Markup::Astro, Markup::Svelte] {
            let text = format!("{quoted}\n<script>2</script>");
            // A quote or brace in a regex is not told from code's own: what follows is still found.
            let found = held(&text, markup);
            assert_eq!(found.last().map(String::as_str), Some("j:2"), "{quoted}");
            assert!(found.len() == 1 || quoted.contains(".test("), "{quoted}: {found:?}");
        }
    }
}

#[test]
fn a_block_in_an_expressions_element_is_one_whatever_its_text_says() {
    let text = "{on && <><br><p>Don't</p>a<script>1</script></>}\n{xs.map((x) => <li>{x}'</li>)}<style>2</style>{a < b}<script>3</script>";
    assert_eq!(held(text, Markup::Astro), ["j:1", "s:2", "j:3"]);
    let svelte = "{#if a < b}<p class=\"x {on ? \"a\" : 'b>'}\">Don't</p>{/if}{@html x}<script>1</script>";
    assert_eq!(held(svelte, Markup::Svelte), ["j:1"]);
}

#[test]
fn an_element_or_brace_left_open_hides_no_block_after_it() {
    assert_eq!(held("{a && <p>x}<script>1</script>", Markup::Astro), ["j:1"]);
    for text in
        ["{ a <script>1</script>", "<p title=\"x><script>1</script>", "{`<script>1</script>", "{a}}<script>1</script>"]
    {
        assert_eq!(held(text, Markup::Svelte), ["j:1"], "{text}");
    }
}

#[test]
fn a_vue_components_blocks_are_those_at_its_top_level() {
    let text = "<docs>\n<script>1</script>\n</docs>\n<template lang=\"html\"><template #a><b/></template><script>2</script><!-- </template> --></template>\n<script>3</script><script setup>4</script><style>5</style>";
    assert_eq!(held(text, Markup::Vue), ["j:3", "j:4", "s:5"]);
    // One `<template>` too many: the last `</template>` ends it.
    assert_eq!(held("<template><template></template><script>1</script>", Markup::Vue), ["j:1"]);
    assert_eq!(held("<template/><i18n src=\"a\"/>a < b<script>1</script>", Markup::Vue), ["j:1"]);
}

#[test]
fn a_fence_is_a_line_of_dashes_that_is_code() {
    let held = |text: &str| fence(text).map(|f| text[f].to_owned());
    assert_eq!(held("---\na\n---\n<p>"), Some("\na\n".to_owned()));
    assert_eq!(held("\u{feff}\n<!-- x -->\n--- a\n  ---"), Some(" a\n  ".to_owned()));
    let quoted = "---\n// don't {\nconst t = `\n---\n${`\n---\n`}`;\n/*\n---\n*/\n---\n<p>\n---\n";
    assert_eq!(held(quoted), Some(quoted[3..quoted.find("---\n<p>").unwrap()].to_owned()));
    // A backtick in a regex: the first line of dashes.
    assert_eq!(held("---\n/`/;\n---\n<p>"), Some("\n/`/;\n".to_owned()));
    for none in ["<p>\n---\na\n---", "---\na", "", "<!-- "] {
        assert_eq!(held(none), None, "{none:?}");
    }
}

#[test]
fn hostile_text_is_read_in_one_pass() {
    let start = Instant::now();
    let units = [
        "<",
        "<a",
        "<a ",
        "<a>",
        "{<a>",
        "{`${",
        "{",
        "}",
        "{'",
        "{\"\\",
        "{/*",
        "{//",
        "<!--",
        "---\n",
        "`",
        "<template>",
        "</template>",
        "<template ",
        "<script>",
        "<script {",
        "<style/>",
        "é{<ü",
        "<a \"{",
        "<script></script>",
    ];
    for unit in units {
        for lead in ["", "---\n", "{", "<template>"] {
            let text = format!("{lead}{}", unit.repeat(20_000));
            for markup in [Markup::Page, Markup::Astro, Markup::Svelte, Markup::Vue] {
                blocks(&text, markup);
            }
        }
    }
    assert!(start.elapsed() < Duration::from_secs(20), "{:?}", start.elapsed());
}
