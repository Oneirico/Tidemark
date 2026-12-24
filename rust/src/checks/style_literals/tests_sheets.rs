//! Stylesheets (#141): each rule with what it must count beside what it must not.
use std::path::Path;

use serde_json::{Value, json};

use super::StyleLiterals;
use crate::checks::context::{Ctx, StyleFile};
use crate::checks::finding::Scope;
use crate::checks::{Check, Output};

/// `line kind declaration`, in order found.
fn found(settings: Value, files: &[(&str, &str)]) -> Vec<String> {
    let sheet = |(rel, text): &(&str, &str)| {
        StyleFile::new((*rel).to_owned(), rel.contains("test"), Scope::Runtime, (*text).to_owned())
    };
    let sheets: Vec<StyleFile> = files.iter().map(sheet).collect();
    let settings = settings.as_object().cloned().unwrap_or_default();
    assert_eq!(StyleLiterals.validate(&settings), Ok(()));
    let ctx = Ctx { stylesheets: &sheets, ..Ctx::new(Path::new("."), &[]) };
    let shown = |o: Output| match o {
        Output::Finding(f) => {
            assert_eq!(f.key, f.rule, "keyed by kind alone");
            Some(format!("{} {} {}", f.line, f.rule, f.message.split('`').nth(1).unwrap_or_default()))
        }
        _ => None,
    };
    StyleLiterals.run(&ctx, &settings).into_iter().filter_map(shown).collect()
}

fn css(text: &str) -> Vec<String> {
    found(json!({}), &[("src/a.css", text)])
}

const NONE: [&str; 0] = [];

#[test]
fn sizes_colours_and_z_index_in_a_rule_are_counted() {
    let text = "a {\n  padding-top: 12px;\n  border-top-left-radius: 1rem;\n  color: #333;\n  background: RGBA(0,0,0,.4);\n  z-index: 1000 !important;\n  line-height: 1.5;\n}\n";
    let want = [
        "2 size padding-top: 12px",
        "3 size border-top-left-radius: 1rem",
        "4 colour color: #333",
        "5 colour background: RGBA(0,0,0,.4)",
        "6 z-index z-index: 1000",
        "7 size line-height: 1.5",
    ];
    assert_eq!(css(text), want);
}

#[test]
fn tokens_and_the_allowances_are_not() {
    let text =
        "a { padding: var(--space-2); margin: 0 auto; gap: 0px; width: 100%; height: 100vh; color: var(--ink, #333);
  z-index: var(--z-modal); border-width: 1px; font-weight: 700; color: red; background: rgb(var(--ink-rgb) / .5);
  -webkit-border-radius: 4px }";
    assert_eq!(css(text), NONE);
}

#[test]
fn a_custom_property_is_the_token_being_defined() {
    assert_eq!(css(":root { --space-2: 8px; --ink: #333; --z-modal: 10; }"), NONE);
    assert_eq!(css(":root { --space-2: 8px; gap: 8px }"), ["1 size gap: 8px"]);
}

#[test]
fn a_shorthand_is_one_finding_judged_part_by_part() {
    assert_eq!(css("a { padding: 4px 8px 4px 8px }"), ["1 size padding: 4px 8px 4px 8px"]);
    assert_eq!(css("a { padding: var(--a) 12px }"), ["1 size padding: var(--a) 12px"]);
    assert_eq!(css("a { padding: 0 var(--a); border-radius: var(--a)/var(--b) }"), NONE);
    let shadow = "a { box-shadow: 0 1px 2px var(--shade), 0 0 4px #0003 }";
    assert_eq!(css(shadow), ["1 colour box-shadow: 0 1px 2px var(--shade), 0 0 4px #0003"]);
    assert_eq!(css("a { box-shadow: 0 1px 2px var(--shade) }"), NONE);
}

#[test]
fn a_call_counts_for_a_length_typed_into_it_and_not_for_a_factor() {
    let text = "a { width: calc(100% - 24px); font-size: clamp(1rem, 2vw, 2rem) }";
    assert_eq!(css(text), ["1 size width: calc(100% - 24px)", "1 size font-size: clamp(1rem, 2vw, 2rem)"]);
    let factors = "a { width: calc(100% / 3); height: calc(var(--h) - 4px); top: env(safe-area-inset-top, 0px) }";
    assert_eq!(css(factors), NONE);
}

#[test]
fn an_at_rules_condition_and_descriptors_are_not_values() {
    let text = "@media (min-width: 600px) { a { gap: 8px } }\n@container (width > 40rem) { a { color: #fff } }";
    assert_eq!(css(text), ["1 size gap: 8px", "2 colour color: #fff"]);
    let text = "@media (min-width: 600px) { a { gap: var(--g) } }\n@page { margin: 20px }\n@property --c { syntax: '<color>'; inherits: true; initial-value: #fff }";
    assert_eq!(css(text), NONE);
}

#[test]
fn what_a_comment_a_string_or_a_url_says_is_not_a_value() {
    let text = "a { /* gap: 8px; color: #fff */ content: \"#fff\"; fill: url(#fade); background: url('a.svg#fff') }\n#fade { }";
    assert_eq!(css(text), NONE);
    let text = "a { /* why */ gap: /* odd */ 8px; background: url(a.svg) #fff }";
    assert_eq!(css(text), ["1 size gap: 8px", "1 colour background: url() #fff"]);
}

#[test]
fn a_masks_colour_is_its_opacity() {
    let text = "a { mask-image: linear-gradient(#000, transparent); -webkit-mask: linear-gradient(#000 0 0) }";
    assert_eq!(css(text), NONE);
    assert_eq!(css("a { background: linear-gradient(#000 0 0) }"), ["1 colour background: linear-gradient(#000 0 0)"]);
}

#[test]
fn a_style_block_counts_and_the_rest_of_the_page_does_not() {
    let page = "<p style=\"gap: 1px\">gap: 2px</p>\n<style>\n  p { gap: 3px }\n</style>\n";
    for rel in ["a.html", "a.astro", "a.svelte", "a.vue"] {
        assert_eq!(found(json!({}), &[(rel, page)]), ["3 size gap: 3px"], "{rel}");
    }
    assert_eq!(found(json!({}), &[("a.vue", "<style lang=\"scss\">p { gap: 3px }</style>")]), NONE);
}

#[test]
fn the_settings_hold_for_stylesheets_in_either_spelling() {
    let text = "a { padding: 0; margin: 1px; width: 50%; letter-spacing: 2px; color: #000; z-index: 1 }";
    let files = [("src/a.css", text), ("src/theme/tokens.css", "a { gap: 8px }"), ("src/a.test.css", "a { gap: 8px }")];
    let all = ["1 size margin: 1px", "1 colour color: #000", "1 z-index z-index: 1", "1 size gap: 8px"];
    assert_eq!(found(json!({}), &files), all);
    for sizes in [json!(["width", "letterSpacing", "margin"]), json!(["width", "letter-*", "margin"])] {
        let settings = json!({
            "sizes": sizes, "allow": ["1px"], "percentages": false,
            "ignore": ["colour", "z-index"], "tokens": ["src/theme/**"],
        });
        assert_eq!(found(settings, &files), ["1 size width: 50%", "1 size letter-spacing: 2px"]);
    }
}

#[test]
fn a_long_value_is_cut_in_the_message() {
    let text = format!("a {{ background: linear-gradient({} #fff) }}", "é ".repeat(80));
    let got = css(&text);
    assert!(got.first().is_some_and(|m| m.ends_with('…') && m.chars().count() < 100), "{got:?}");
}
