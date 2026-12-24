//! Tokens (#146): the one a value equals is named, with nothing else about
//! the finding changed; one a style reads that nothing defines is a finding.
use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{Value, json};

use super::StyleLiterals;
use crate::checks::context::{Ctx, SourceFile, StyleFile};
use crate::checks::custom_properties::Properties;
use crate::checks::finding::{Finding, Scope, Severity};
use crate::checks::test_count::harness::source;
use crate::checks::{Check, Output};
use crate::lang::pack_of;
use crate::lang::stylesheet::is_stylesheet;

/// Every finding in `files`, with the tree's tokens or without.
fn run(settings: Value, files: &[(&str, &str)], tokens: bool) -> Vec<Finding> {
    let blobs: BTreeMap<String, Vec<u8>> =
        files.iter().map(|(rel, text)| ((*rel).to_owned(), text.as_bytes().to_vec())).collect();
    let tree: Vec<String> = blobs.keys().cloned().collect();
    let sources: Vec<SourceFile> =
        files.iter().filter(|(rel, _)| pack_of(rel).is_some()).map(|(rel, text)| source(rel, text)).collect();
    let sheet = |(rel, text): &(&str, &str)| {
        StyleFile::new((*rel).to_owned(), rel.contains("test"), Scope::Runtime, (*text).to_owned())
    };
    let sheets: Vec<StyleFile> = files.iter().filter(|(rel, _)| is_stylesheet(rel)).map(sheet).collect();
    let root = Path::new("/tidemark-tokens-test-nowhere");
    let properties = Properties::new(root, &tree, Some(&blobs), 1);
    let settings = settings.as_object().cloned().unwrap_or_default();
    assert_eq!(StyleLiterals.validate(&settings), Ok(()));
    let ctx = Ctx { stylesheets: &sheets, properties: tokens.then_some(&properties), ..Ctx::new(root, &sources) };
    let finding = |o: Output| match o {
        Output::Finding(f) => Some(f),
        _ => None,
    };
    StyleLiterals.run(&ctx, &settings).into_iter().filter_map(finding).collect()
}

pub(super) fn messages(files: &[(&str, &str)]) -> Vec<String> {
    run(json!({}), files, true).into_iter().map(|f| f.message).collect()
}

/// `file:line token` of each token nothing defines.
pub(super) fn undefined(settings: Value, files: &[(&str, &str)]) -> Vec<String> {
    let all = run(settings, files, true).into_iter().filter(|f| f.rule == "undefined-token");
    all.map(|f| format!("{}:{} {}", f.file, f.line, f.key)).collect()
}

const NONE: [&str; 0] = [];

/// A repository that defines its own `--t-*` family, and reads it.
pub(super) const TOKENS: (&str, &str) = (
    "src/tokens.css",
    ":root { --t-ink: #1a2b3c; --t-line: #ccc; --t-gap: 8px; --t-top: 10 }
.x { color: var(--t-ink); border-color: var(--t-line); padding: var(--t-gap) var(--t-gap); z-index: var(--t-top) }\n",
);

#[test]
fn a_value_that_equals_a_token_is_told_its_name() {
    let css = "a { color: #1A2B3C; padding: 8px 9px; border: 1px solid #cccccc; z-index: 10 }";
    let tsx = "const s = <i style={{ paddingTop: 8, zIndex: 10, color: \"rgb(26, 43, 60)\", margin: 8 }} />;\n";
    let want = [
        "`paddingTop: 8`: this is `--t-gap`; take it from the token",
        "`zIndex: 10`: this is `--t-top`; take it from the token",
        "`color: \"rgb(26, 43, 60)\"`: this is `--t-ink`; take it from the token",
        // Read for no margin, so not suggested for one.
        "`margin: 8`: a size typed by hand; take it from the spacing and type scale (a token)",
        "`color: #1A2B3C`: this is `--t-ink`; take it from the token",
        "`padding: 8px 9px`: `8px` is `--t-gap`; take it from the token",
        "`border: 1px solid #cccccc`: `#cccccc` is `--t-line`; take it from the token",
        "`z-index: 10`: this is `--t-top`; take it from the token",
    ];
    assert_eq!(messages(&[("src/a.css", css), ("src/b.tsx", tsx), TOKENS]), want);
}

#[test]
fn several_tokens_of_one_value_are_named_two_at_most_and_a_theme_is_said() {
    let css = ":root { --a: #111; --b: #111; --c: #111 }\n.dark { --b: #eee }
.x { color: var(--b) } .y { color: var(--b) } .z { color: var(--c) } .w { color: var(--a) }\nb { color: #111 }";
    let want = "`color: #111`: this is `--b` (which another rule changes) or `--a`; take it from the token";
    assert_eq!(messages(&[("a.css", css)]), [want]);
}

#[test]
fn naming_a_token_changes_nothing_a_baseline_records() {
    let css = "a { color: #1a2b3c; padding: 0 8px; gap: 3px; top: 8px; z-index: 10 }";
    let files = [("src/a.css", css), ("src/b.tsx", "const cardStyle = { color: \"#1a2b3c\", gap: 8 };\n"), TOKENS];
    let marks = |tokens| -> Vec<_> {
        let all = run(json!({}), &files, tokens).into_iter();
        all.map(|f| (f.baseline_key(), f.line, f.severity, f.measure)).collect()
    };
    assert_eq!(marks(true).len(), 7);
    assert_eq!(marks(true), marks(false));
}

#[test]
fn a_token_read_that_nothing_defines_is_a_finding() {
    let css = "a { color: var(--t-ikn) }\nb { top: 1px; fill: var(--t-ikn); --own: calc(var(--t-gpa) * 2) }";
    let tsx = "const s = <i style={{ color: \"var(--t-inc)\" }} />;\n";
    let files = [("src/a.css", css), ("src/b.tsx", tsx), TOKENS];
    // Three missing of seven is no family of the repository's own: it says none is supplied.
    let strict = json!({"supplied": []});
    assert_eq!(undefined(strict, &files), ["src/b.tsx:1 --t-inc", "src/a.css:1 --t-ikn", "src/a.css:2 --t-gpa"]);
    let one = [("src/a.css", "a { color: var(--t-ikn) }"), TOKENS];
    let found = run(json!({}), &one, true);
    let got: Vec<_> = found.iter().map(|f| (f.rule.as_str(), f.key.as_str(), f.severity)).collect();
    assert_eq!(got, [("undefined-token", "--t-ikn", Severity::Medium)]);
    assert!(found.iter().all(|f| f.message.starts_with("`var(--t-ikn)`: nothing in the repository defines")));
}

#[test]
fn a_token_with_a_fallback_or_defined_in_any_way_is_not() {
    let reads = ("src/a.css", "a { color: var(--t-new); top: var(--host-other, 8px) }");
    assert_eq!(undefined(json!({}), &[reads, TOKENS]), ["src/a.css:1 --t-new"]);
    for defines in [
        ("src/b.js", "el.style.setProperty(\"--t-new\", x);\n"),
        ("src/b.jsx", "const a = <i style={{ \"--t-new\": 3 }} />;\n"),
        ("src/b.css", "@property --t-new { syntax: '*'; inherits: true }"),
        ("src/b.html", "<style>.k { --t-new: 3px }</style>"),
        ("src/b.html", "<p style=\"--t-new: 3px\">"),
        ("src/b.scss", "$x: 3px;\n.k { --t-new: #{$x} }"),
        ("src/b.py", "STYLE = '--t-new: 3px'\n"),
        ("src/b.ts", "export const cssVar = (k: string) => `--t-${k}`;\n"),
        ("src/a.test.css", ".k { --t-new: 3px }"),
        ("README.md", "The page that embeds this sets `--t-new`."),
    ] {
        assert_eq!(undefined(json!({}), &[reads, defines, TOKENS]), NONE, "{defines:?}");
    }
}

#[test]
fn a_token_that_may_come_from_outside_is_not_until_the_repository_says_what_does() {
    let theme = ("src/a.css", "a { color: var(--theme-bg); top: var(--t-new) }");
    // `--theme-*` is no family of this repository; `--t-*` is.
    assert_eq!(undefined(json!({}), &[theme, TOKENS]), ["src/a.css:1 --t-new"]);
    // A sheet that is not here to be read may define either.
    for brings in [
        ("src/b.css", "@import \"tailwindcss\";"),
        ("src/b.ts", "import \"@acme/kit/tokens.css\";\n"),
        ("src/b.html", "<link rel=\"stylesheet\" href=\"https://cdn.example/kit.css\">"),
        ("src/b.ts", "import \"./tokens.generated.css\";\n"),
    ] {
        assert_eq!(undefined(json!({}), &[theme, brings, TOKENS]), NONE, "{brings:?}");
        let supplied = json!({"supplied": ["--theme-*"]});
        assert_eq!(undefined(supplied, &[theme, brings, TOKENS]), ["src/a.css:1 --t-new"], "{brings:?}");
    }
    let held = ("src/b.ts", "import \"./tokens.css\";\n");
    assert_eq!(undefined(json!({}), &[theme, held, TOKENS]), ["src/a.css:1 --t-new"]);
}

#[test]
fn the_settings_hold_for_an_undefined_token() {
    let files = [("src/a.css", "a { color: var(--t-new); gap: 3px }"), TOKENS];
    assert_eq!(undefined(json!({"ignore": ["undefined-token"]}), &files), NONE);
    // A file that defines tokens has no debt in its values; a token it reads must still be there.
    let scale = run(json!({"tokens": ["src/**"]}), &files, true);
    assert_eq!(scale.iter().map(|f| f.key.as_str()).collect::<Vec<_>>(), ["--t-new"]);
    let refused = |s: Value| StyleLiterals.validate(s.as_object().unwrap());
    assert_eq!(refused(json!({"supplied": "--x"})), Err("supplied: expected an array of strings".into()));
}
