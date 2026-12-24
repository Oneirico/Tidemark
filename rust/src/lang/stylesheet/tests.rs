use std::time::{Duration, Instant};

use super::*;

/// `row property: value`, 1-based, in order.
fn declared(path: &str, text: &str) -> Vec<String> {
    let sheet = read(path, text);
    sheet.declarations.iter().map(|d| format!("{} {}: {}", d.row + 1, d.property, d.value)).collect()
}

#[test]
fn declarations_are_read_and_selectors_are_not() {
    let css = "a:hover, #fade, .sm\\:p-\\[8px\\] {\n  PADDING: 4px\n    8px;\n  color:#FFF!important\n}\n.b{--Gap: 8px;margin:0 ! important}";
    assert_eq!(declared("a.css", css), ["2 padding: 4px 8px", "4 color: #FFF", "6 --Gap: 8px", "6 margin: 0"]);
}

#[test]
fn comments_strings_and_urls_hold_no_value() {
    let css = r##"a { /* padding: 9px; } */
  content: "} b { top: 8px; #fff"; background: url(data:image/svg+xml;fill='#fff') #111;
  mask: url( "x;}#abc" ); fill: url(#fade); quotes: 'it\'s' "\""; left: 1px }
"##;
    let want = ["2 content: \"\"", "2 background: url() #111", "3 mask: url( \"\" )", "3 fill: url()"];
    assert_eq!(declared("a.css", css), [&want[..], &["3 quotes: \"\" \"\"", "3 left: 1px"]].concat());
    let sheet = read("a.css", css);
    let comments: Vec<&str> = sheet.comments.iter().filter_map(|c| css.get(c.start_byte..c.end_byte)).collect();
    assert_eq!(comments, ["/* padding: 9px; } */"]);
}

#[test]
fn at_rules_that_group_are_entered_and_those_that_describe_are_not() {
    let css = "@import url(x.css);\n@media (min-width: 600px) { @supports (gap: 1px) { a { gap: 2px } } }
@layer base { b { top: 3px; &:hover { top: 4px } @media print { top: 5px } } }
@keyframes in { from { left: 6px } }
@font-face { src: url(a.woff); font-weight: 400 }
@page :first { margin: 7px; @top-left { margin: 8px } }
@property --x { syntax: '<color>'; initial-value: #fff }
c { left: 9px }
";
    let want = ["2 gap: 2px", "3 top: 3px", "3 top: 4px", "3 top: 5px", "4 left: 6px", "8 left: 9px"];
    assert_eq!(declared("a.css", css), want);
}

#[test]
fn a_custom_property_may_hold_a_block_and_broken_css_does_not_hide_the_rest() {
    let css =
        "a { --x: { top: 1px; }; left: 2px }\nb { content: \"open\n; top: 3px }\n} c { width: calc(1px }\nd { top: 4px";
    let want =
        ["1 --x: { top: 1px; }", "1 left: 2px", "2 content: \"\"", "3 top: 3px", "4 width: calc(1px", "5 top: 4px"];
    assert_eq!(declared("a.css", css), want);
    // Outside a rule, and a template's or a preprocessor's own words, nothing is declared.
    assert_eq!(declared("a.css", "top: 1px; $gap: 8px; a { $b: 2px; @c: 3px; *zoom: 1; {% if x: 4px %} }"), [""; 0]);
}

#[test]
fn style_blocks_are_found_by_file_and_line() {
    let astro = "---\nconst s = '<style>a{top:1px}</style>';\n---\n<p>x</p>\n<style define:vars={{ wide: 2 > 1 }} is:global>\n  a { top: 2px }\n</style>\n<STYLE lang='postcss'>b{top:3px}</STYLE>\n";
    assert_eq!(declared("p.astro", astro), ["6 top: 2px", "8 top: 3px"]);
    let html = "<!-- <style>a{top:1px}</style> -->\n<script>const s = '<style>a{top:2px}';</script>\n<styled>a{top:3px}</styled>\n<style type=\"text/css\" title='>'>\na{top:4px}</style><b style=\"top:5px\">\n<style>c{top:6px}";
    assert_eq!(declared("P.HTML", html), ["5 top: 4px", "6 top: 6px"]);
    let vue =
        "<style src=\"./a.css\" />\n<style lang=\"scss\" scoped>a{top:1px}</style>\n<style scoped>a{top:2px}</style>";
    assert_eq!(declared("c.vue", vue), ["3 top: 2px"]);
    assert_eq!(declared("c.svelte", vue), ["3 top: 2px"]);
}

#[test]
fn a_blocks_comments_are_where_they_are_in_the_file() {
    let text = "<style>\na{}\n/* one\n two */ b{top:1px}\n</style>";
    let sheet = read("a.html", text);
    let raw: Vec<String> = text.split('\n').map(str::to_owned).collect();
    let code = crate::lang::blank_comments(&raw, &sheet.comments);
    assert_eq!(code, ["<style>", "a{}", "      ", "        b{top:1px}", "</style>"]);
}

#[test]
fn only_stylesheets_and_pages_are_read() {
    for path in ["a.css", "x/a.module.css", "A.CSS", "a.html", "a.astro", "a.svelte", "a.vue"] {
        assert!(is_stylesheet(path), "{path}");
        // A component's scripts are a pack's (#150); its styles are not.
        let component = crate::lang::component::is_component(path);
        assert_eq!(crate::lang::pack_of(path).is_some(), component, "{path}");
    }
    for path in ["a.scss", "a.sass", "a.less", "a.min.css", "a.tsx", "css", "a.css/b", "a.md"] {
        assert!(!is_stylesheet(path), "{path}");
    }
}

#[test]
fn hostile_text_is_read_in_one_pass() {
    let start = Instant::now();
    for unit in ["{", "}", "(", "url(", "\"", "/*", "--a:{", "a:b;", "\\", "é{ü:1"] {
        read("a.css", &unit.repeat(200_000));
    }
    for unit in ["<", "<style", "<style>", "<style {", "<script>", "<!--", "</style", "<style/>", "<style>a{}</style>"]
    {
        read("a.astro", &unit.repeat(100_000));
    }
    assert!(start.elapsed() < Duration::from_secs(20), "{:?}", start.elapsed());
}
