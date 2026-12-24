//! Which custom properties a text reads, names and builds, and the sheets it brings in (#146).
use std::time::{Duration, Instant};

use super::imports::imported;
use super::names::{missing, names, uses};
use super::read;

fn list(names: &std::collections::BTreeSet<String>) -> Vec<&str> {
    names.iter().map(String::as_str).collect()
}

#[test]
fn a_name_that_is_not_read_is_named_whatever_the_language() {
    for text in [
        ":root { --a: 8px }",
        "@property --a { syntax: '*' }",
        "el.style.setProperty(\"--a\", x)",
        "<i style={{ '--a': 3 }} />",
        "<i style=\"--a: 3\">",
        "$gap: 2px;\n.b { --a: #{$gap}; }",
        "variable: '--a',",
        "`--a: ${x};`",
    ] {
        let got = names(text);
        assert_eq!((list(&got.named), list(&got.read)), (vec!["--a"], vec![]), "{text}");
    }
    let got = names("a { top: var(--b); left: VAR( --c , 1px) } getComputedStyle(e).getPropertyValue('--d')");
    assert_eq!((list(&got.read), list(&got.named)), (vec!["--b", "--c", "--d"], vec![]));
    // A class is no custom property, however it is spelt.
    assert_eq!(names(".card--wide {} .a__b--c {} /* ---- x */"), names(""));
}

#[test]
fn a_name_built_as_the_code_runs_is_known_by_its_beginning() {
    for text in [
        "`--bg-${name}`",
        "\"--bg-\" + name",
        "--bg-#{$name}: 1px",
        "--bg-{{ name }}: 1px",
        "f\"--bg-{name}\"",
        "'--bg-' . $name",
    ] {
        let got = names(text);
        assert_eq!((list(&got.built), list(&got.named)), (vec!["--bg-"], vec![]), "{text}");
    }
    // Read by a built name: nothing is defined by it, and no whole name is read.
    assert_eq!(names("`var(--bg-${name})`"), names(""));
    // A command's flag, and the same beside styles.
    assert_eq!(names("args.push(`--${flag}`)"), names(""));
    assert_eq!(list(&names("e.style.setProperty(`--${key}`, v)").built), ["--"]);
}

#[test]
fn a_token_with_a_fallback_can_be_missing_and_what_it_falls_back_to_cannot() {
    let known = |t: &str| t == "--known";
    let cases: &[(&str, &[&str])] = &[
        ("var(--a)", &["--a"]),
        ("var(--known)", &[]),
        ("var(--a, 8px)", &[]),
        ("var(--a,)", &[]),
        ("calc(var( --a ) + var(--b))", &["--a", "--b"]),
        ("var(--a, var(--b))", &["--b"]),
        ("var(--known, var(--b)) var(--c)", &["--c"]),
        ("var(--known, calc(1px + var(--b))) var(--c)", &["--c"]),
        ("var(--a-${x}) var(--a", &[]),
    ];
    for (value, want) in cases {
        assert_eq!(missing(value, known), *want, "{value}");
    }
}

#[test]
fn a_property_is_paired_with_the_value_that_reads_a_token() {
    let text = "{ padding: \"0 var(--a)\", top: 4 }\nconst css = `a{color:var(--b);left:1px}`";
    assert_eq!(uses(text), [("padding", "0 var(--a)"), ("color", "var(--b)")]);
}

#[test]
fn the_sheets_a_text_brings_in() {
    let text = r#"@import "tailwindcss"; @import url(https://a.example/x.css); @use 'sass:math';
import "./a.css"; import s from "pkg/b.module.css?inline"; require('c.scss');
<link rel="stylesheet" href="/d.css"> <link href="/icon.svg"> <a href="/e.css">"#;
    let want =
        ["tailwindcss", "https://a.example/x.css", "sass:math", "./a.css", "pkg/b.module.css", "c.scss", "/d.css"];
    assert_eq!(imported(text), want);
    assert!(imported("// @import closure of the entry\nimport x from './a.js'").is_empty());
}

#[test]
fn a_declaration_for_the_whole_page_is_told_from_a_themes() {
    let css = ":root, :host { --a: 1 }\n@theme inline { --a: 1 }\n@layer base { html { --a: 1 } }
.card { --a: 2 }\n:root[data-theme=dark] { --a: 2 }\n@media (width > 9px) { :root { --a: 2 } }\n:root { @media print { --a: 2 } .b & { --a: 2 } }";
    let sheet = read("a.css", css);
    let base: Vec<(&str, bool)> = sheet.declarations.iter().map(|d| (d.value.as_str(), d.base)).collect();
    assert_eq!(
        base,
        [("1", true), ("1", true), ("1", true), ("2", false), ("2", false), ("2", false), ("2", false), ("2", false)]
    );
}

#[test]
fn hostile_text_is_read_in_one_pass() {
    let start = Instant::now();
    for unit in ["--", "var(--a,", "var(--a)", "a:var(", "--a${", "<link ", "@import ", "import \"", "a:"] {
        let text = unit.repeat(100_000);
        let _ = (names(&text), uses(&text), imported(&text));
        let _ = (missing(&text, |_| true), missing(&text, |_| false));
    }
    assert!(start.elapsed() < Duration::from_secs(20), "{:?}", start.elapsed());
}
