//! A component file (`.astro`, `.svelte`, `.vue`) is source and a stylesheet
//! (#150): its scripts are given to every check of code, at the file's own
//! lines, its styles to `style-literals`, and its markup to neither.
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use super::config::load_config;
use super::run::{RunOptions, RunResult, Tree, run_with};

fn run_on(files: &[(&str, &str)], options: &RunOptions) -> RunResult {
    let nowhere = Path::new("/tidemark-components-test-nowhere");
    let blobs: BTreeMap<String, Vec<u8>> =
        files.iter().map(|(k, v)| ((*k).to_owned(), v.as_bytes().to_vec())).collect();
    run_with(nowhere, load_config(nowhere).unwrap(), Tree::Memory(&blobs), options).unwrap()
}

/// `file:line check/rule`, sorted.
fn found(files: &[(&str, &str)]) -> Vec<String> {
    listed(&run_on(files, &RunOptions::default()))
}

fn listed(run: &RunResult) -> Vec<String> {
    let of = |f: &crate::checks::finding::Finding| format!("{}:{} {}/{}", f.file, f.line, f.check, f.rule);
    let mut out: Vec<String> = run.findings.iter().map(of).collect();
    out.sort();
    out
}

const RATE: (&str, &str) = ("src/rate.ts", "export const rate = 2;\n");
const TESTED: (&str, &str) =
    ("test/rate.test.ts", "import { rate } from '../src/rate';\ntest('rate', () => expect(rate).toBe(2));\n");

#[test]
fn a_module_only_a_component_imports_is_used_and_what_it_reads_is_read() {
    let astro =
        "---\nimport { rate } from './rate';\nconst secret = process.env.SECRET_THING;\n---\n<p>{rate}{secret}</p>\n";
    assert_eq!(found(&[RATE, TESTED, ("src/page.astro", astro)]), ["src/page.astro:3 env/undeclared"]);
    for (rel, text) in [
        ("src/A.svelte", "<p>{rate}</p>\n<script lang=\"ts\">\nimport { rate } from './rate';\n</script>"),
        ("src/A.vue", "<script setup>\nimport { rate } from './rate.ts'\n</script>\n<template>{{ rate }}</template>"),
        ("src/A.vue", "<script src=\"./rate.ts\"></script>"),
        ("src/a.astro", "<script>import './rate';</script>"),
        ("src/a.astro", "<script src=\"./rate.ts\"></script>"),
    ] {
        assert!(found(&[RATE, TESTED, (rel, text)]).is_empty(), "{text}");
    }
}

#[test]
fn an_import_no_script_makes_is_none() {
    for (rel, text) in [
        (
            "src/page.astro",
            "---\n// import { rate } from './rate';\n---\n<p>import './rate'; process.env.SECRET_THING</p>",
        ),
        ("src/A.svelte", "<!-- <script>import './rate';</script> -->\n{\"<script>import './rate';</script>\"}"),
        ("src/A.vue", "<script type=\"application/ld+json\">{ \"a\": \"import './rate'\" }</script>"),
        ("src/page.astro", "<script is:inline src=\"./rate.js\"></script>"),
    ] {
        assert_eq!(found(&[RATE, TESTED, (rel, text)]), ["src/rate.ts:0 test-only-code/test-only"], "{text}");
    }
}

#[test]
fn a_component_only_tests_import_is_a_routers_to_use() {
    let page = ("src/pages/about.astro", "---\nconst a = 1;\n---\n<p>{a}</p>");
    let test = (
        "test/about.test.ts",
        "import About from '../src/pages/about.astro';\ntest('a', () => expect(About).toBe(1));\n",
    );
    assert!(found(&[page, test]).is_empty());
}

#[test]
fn a_component_and_the_module_beside_it_are_two_files_of_the_graph() {
    let card = "---\nimport { size } from './Card';\n---\n<p>{size}</p>";
    let own = "import Card from './Card.astro';\nexport const size = Card ? 1 : 2;\n";
    assert!(found(&[("src/Card.astro", card), ("src/Card.ts", "export const size = 1;\n")]).is_empty());
    assert_eq!(found(&[("src/Card.astro", card), ("src/Card.ts", own)]), ["src/Card.ts:0 cycles/cycle"]);
    // One that shows itself (a tree's node) is no loop.
    let tree = "<script>import Tree from './Tree.vue';</script>\n<template><Tree /></template>";
    assert!(found(&[("src/Tree.vue", tree)]).is_empty());
}

#[test]
fn size_counts_the_scripts_lines_and_no_other() {
    let lines = |n: usize| "a();\n".repeat(n);
    let markup = "<p>text</p>\n".repeat(900);
    let page =
        |n: usize| format!("---\n{}---\n{markup}<style>\n{}</style>\n", lines(n), "b { color: red }\n".repeat(900));
    assert!(found(&[("src/a.astro", &page(400))]).is_empty());
    assert_eq!(found(&[("src/a.astro", &page(401))]), ["src/a.astro:1 size/file"]);
}

#[test]
fn markup_is_not_read_as_code() {
    let vue = "<template>\n  <p>TODO: lorem ipsum, catch (e) {} https://api.x.test/v1</p>\n  <!-- TODO: later -->\n</template>\n<script>\n// TODO: now\n</script>\n";
    assert_eq!(found(&[("src/a.vue", vue)]), ["src/a.vue:6 stubs/marker"]);
}

#[test]
fn a_script_that_does_not_parse_is_one_finding() {
    let files = [("src/a.vue", "<template>{{ a b }}</template>\n<script>\nconst = 1;\nlet = = 2;\n</script>")];
    assert_eq!(found(&files), ["src/a.vue:3 parse/syntax"]);
}

const BOTH: &str = "<script>
// tidemark: allow stubs written up in the tracker
// TODO: one
const styles = { gap: 3 };
</script>
<style>
  a { gap: 8px }
  /* tidemark: allow style-literals the logo's own grid */
  b { gap: 8px }
</style>
";

#[test]
fn scripts_and_styles_are_waived_where_they_are_and_counted_once() {
    let edited = RunOptions { changed: Some(BTreeSet::from(["src/a.vue".to_owned()])), ..RunOptions::default() };
    for options in [RunOptions::default(), edited] {
        let run = run_on(&[("src/a.vue", BOTH), ("src/b.css", "a { gap: 0 }")], &options);
        assert_eq!(listed(&run), ["src/a.vue:4 style-literals/size", "src/a.vue:7 style-literals/size"]);
        assert_eq!(run.waived.values().sum::<u32>(), 2);
        assert_eq!((run.files, run.stylesheets), (1, usize::from(options.changed.is_none())));
    }
}

#[test]
fn a_copy_of_a_generated_component_is_the_generators() {
    let body = "export function total(xs) {\n  let sum = 0;\n  for (const x of xs) {\n    if (x.kind === 'a') { sum += x.price * x.count; } else { sum -= x.price / x.count; }\n    log(x.id, sum, x.kind, x.name, x.price);\n  }\n  return sum + xs.length;\n}\n";
    let by_hand = format!("<script>\n{body}</script>");
    let written = format!("<!-- @generated -->\n{by_hand}");
    assert_eq!(found(&[("src/a.vue", &by_hand), ("src/b.vue", &by_hand)]), ["src/b.vue:2 duplication/copied"]);
    assert!(found(&[("src/a.vue", &by_hand), ("src/b.vue", &written)]).is_empty());
}
