//! A value in one spelling, what a property is for, and where a token and a
//! stylesheet come from (#146).
use super::sheets::Sheets;
use super::values::{group, normal};
use super::*;

/// The index of `files`, as a commit's tree gives them.
fn with<R>(files: &[(&str, &str)], ask: impl FnOnce(&Index) -> R) -> R {
    let blobs: BTreeMap<String, Vec<u8>> =
        files.iter().map(|(rel, text)| ((*rel).to_owned(), text.as_bytes().to_vec())).collect();
    let tree: Vec<String> = blobs.keys().cloned().collect();
    let tests = ["**/test/**".to_owned()];
    let aside = ["docs/**".to_owned()];
    let root = Path::new("/tidemark-properties-test-nowhere");
    let properties =
        Properties { tests: &tests, aside: [&aside, &[]], ..Properties::new(root, &tree, Some(&blobs), 2) };
    ask(properties.index())
}

/// The names of the tokens `rel` is told of; one another rule changes, with a `*`.
fn told(files: &[(&str, &str)], rel: &str, property: &str, part: &str) -> Vec<String> {
    let name = |t: Token| format!("{}{}", t.name, if t.changes { "*" } else { "" });
    with(files, |index| index.tokens_for(rel, stylesheet::is_page(rel), property, part).into_iter().map(name).collect())
}

const NONE: [&str; 0] = [];

#[test]
fn a_value_is_equal_however_it_is_written() {
    for same in ["#FFF", "#ffffff", "#ffff", "#FFFFFFFF", "white", "rgb(255, 255, 255)", "RGBA(255 255 255 / 100%)"] {
        assert_eq!(normal(same).as_deref(), Some("#ffffffff"), "{same}");
    }
    assert_eq!(normal("rgba(0,0,0,.5)"), normal("rgb(0% 0% 0% / 50%)"));
    assert_eq!(normal("hsl(210, 50%, 40%)"), normal("hsl(210deg 50% 40%)"));
    assert_eq!((normal(".50rem"), normal("8.0px")), (Some("0.5rem".to_owned()), Some("8px".to_owned())));
    // Another alpha, another unit or no single value is not equal.
    assert_ne!(normal("#fff8"), normal("#fff"));
    assert_ne!(normal("1rem"), normal("16px"));
    for none in ["8vw", "50%", "red", "calc(1px + 2px)", "var(--a)", "#ggg", "#fffff", "rgb(1 2)", "rgb(300 0 0)", ""] {
        assert_eq!(normal(none), None, "{none}");
    }
}

#[test]
fn a_property_is_grouped_by_what_it_takes_a_value_for() {
    let cases = [
        ("paddingTop", Some("padding")),
        ("borderTopLeftRadius", Some("corner")),
        ("WebkitBorderRadius", Some("corner")),
        ("borderColor", Some("line")),
        ("backgroundColor", Some("ground")),
        ("rowGap", Some("gap")),
        ("letterSpacing", None),
    ];
    for (property, want) in cases {
        assert_eq!(group(property), want, "{property}");
    }
}

#[test]
fn a_token_is_told_only_for_what_styles_read_it_for() {
    let css = ":root { --radius: 8px; --space: 8px; --bar: 8px; --idle: 8px }
.a { border-radius: var(--radius); padding: 0 var(--space); margin: calc(var(--bar) + 1px) }";
    let files = [("a.css", css)];
    assert_eq!(told(&files, "a.css", "padding", "8px"), ["--space"]);
    assert_eq!(told(&files, "a.css", "borderRadius", "8.0px"), ["--radius"]);
    // Read in none, worked out from one, or read nowhere: nothing to say.
    for property in ["gap", "margin", "width"] {
        assert_eq!(told(&files, "a.css", property, "8px"), NONE, "{property}");
    }
}

#[test]
fn the_most_read_comes_first_and_a_colour_nothing_reads_has_its_value() {
    let css = ":root { --b: #111; --a: #111; --c: #111; --idle: #222 }
.x { color: var(--c) } .y { color: var(--c) } .z { color: var(--b) } .w { color: var(--a) } .v { background: var(--idle2) }";
    let files = [("a.css", css)];
    assert_eq!(told(&files, "a.css", "color", "#111111"), ["--c", "--a", "--b"]);
    assert_eq!(told(&files, "a.css", "backgroundColor", "#111"), NONE);
    assert_eq!(told(&files, "a.css", "backgroundColor", "#222"), ["--idle"]);
}

#[test]
fn a_theme_changes_a_colour_and_a_token_of_one_component_is_not_shared() {
    let css = ":root { --ink: #111; --pad: 8px; --two: #333 }
[data-theme=dark] { --ink: #eee }\n@media (width < 9px) { :root { --pad: 4px } }\nhtml { --two: #444 }
.card { --edge: #ccc }\n.a { color: var(--ink); padding: var(--pad); border-color: var(--edge) } .b { color: var(--two) }";
    let files = [("a.css", css)];
    assert_eq!(told(&files, "a.css", "color", "#111"), ["--ink*"]);
    // The theme's own value, a size one place changes, a component's token, and one with two values.
    for (property, value) in [("color", "#eee"), ("padding", "8px"), ("borderColor", "#ccc"), ("color", "#333")] {
        assert_eq!(told(&files, "a.css", property, value), NONE, "{property}: {value}");
    }
}

#[test]
fn a_token_that_is_another_name_for_one_has_its_value() {
    let css =
        ":root { --blue: #00f; --accent: var(--blue); --a: var(--b); --b: var(--a) }\n.a { color: var(--accent) }";
    assert_eq!(told(&[("a.css", css)], "a.css", "color", "blue"), NONE);
    assert_eq!(told(&[("a.css", css)], "a.css", "color", "#0000ff"), ["--accent"]);
}

#[test]
fn a_token_is_in_reach_of_the_package_that_defines_or_reads_it() {
    let files = [
        ("one/package.json", "{\"name\": \"one\"}"),
        ("one/css/tokens.css", ":root { --ink: #111 }"),
        ("one/css/a.css", ".a { color: var(--ink) }"),
        ("one/p.html", "<style>.b { left: 0 }</style>"),
        ("one/q.html", "<style>.b { color: var(--ink) }</style>"),
        ("one/C.vue", "<style>.b { --own: 1px }</style>"),
        ("two/package.json", "{\"name\": \"two\"}"),
        ("two/a.css", ".a { left: 0 }"),
        ("three/package.json", "{\"name\": \"three\"}"),
        ("three/a.ts", "const T = { ink: 'var(--ink)' };"),
        ("loose/a.css", ".a { left: 0 }"),
        ("test/x.css", ":root { --test: #111 } .a { color: var(--test) }"),
    ];
    let at = |rel: &str| told(&files, rel, "color", "#111");
    for rel in ["one/css/a.css", "one/new.tsx", "one/C.vue", "one/D.vue", "one/q.html", "three/a.ts"] {
        assert_eq!(at(rel), ["--ink"], "{rel}");
    }
    // A page has the styles it links; another package, or a folder of its own, what it reads.
    for rel in ["one/p.html", "two/a.css", "loose/a.css"] {
        assert_eq!(at(rel), NONE, "{rel}");
    }
}

#[test]
fn a_token_defined_in_a_string_of_code_has_its_value_where_it_can_be_read() {
    let global = "import { createGlobalStyle } from \"styled-components\";
export const G = createGlobalStyle`:root { --ink: #111; --pad: ${space}px; }`;";
    let own = "import { css } from \"lit\";
export const a = css`:host { --own: #222 } p { color: var(--own) }`;";
    let page = "export const p = `<style>:root { --bg: #333 }</style>`;";
    let files = [("global.ts", global), ("own.ts", own), ("page.ts", page), ("a.css", ".a { left: 0 }")];
    assert_eq!(told(&files, "a.css", "color", "#111"), ["--ink"]);
    assert_eq!(told(&files, "own.ts", "color", "#222"), ["--own"]);
    // A component's own, and a page's, are no other file's.
    for value in ["#222", "#333"] {
        assert_eq!(told(&files, "a.css", "color", value), NONE, "{value}");
    }
    let in_page = |value: &str| with(&files, |index| index.tokens_for("page.ts", true, "color", value).len());
    assert_eq!((in_page("#333"), in_page("#111")), (1, 0));
}

#[test]
fn a_sheet_is_held_by_the_tree_or_brought_in_from_outside() {
    let tree = ["src/a.css", "src/scss/_mixins.scss", "ui/theme.css"].map(str::to_owned);
    let sheets = Sheets::new(&tree, BTreeSet::from(["@acme/ui".to_owned()]));
    let held = [
        "./a.css",
        "/static/a.css",
        "@/x/a.css",
        "a.css",
        "scss/mixins",
        "~/a.css",
        "sass:math",
        "@acme/ui/dist/x.css",
        "@fontsource/some/400.css",
        "https://fonts.example/css2?family=A",
    ];
    for import in held {
        assert!(sheets.hold(import), "{import}");
    }
    for import in [
        "tailwindcss",
        "@pkg/kit/theme.css",
        "pkg/dist/a.css",
        "./tokens.generated.css",
        "//cdn.example/a.css?v=1",
        "~pkg/x",
        "{{ theme }}",
    ] {
        assert!(!sheets.hold(import), "{import}");
    }
}

#[test]
fn tidemarks_own_files_and_a_documents_prose_define_no_token() {
    let files = [
        (".tidemark/baseline.json", "{\"style-literals|undefined-token|a.css|--gone\": 1}"),
        ("README.md", "Give `--host` a value; `--ink` + a border."),
        ("a.css", ".a { color: var(--gone) }"),
    ];
    with(&files, |index| {
        assert!(!index.defines("--gone") && !index.defines("--ink-soft"));
        assert!(index.defines("--host") && index.defines("--ink"));
    });
}
