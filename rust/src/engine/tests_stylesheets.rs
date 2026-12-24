//! A stylesheet is given to the check that reads it and to nothing else
//! (#141): no count of source files, inventory or health moves for it, while
//! `exclude`, `tests`, tooling, waivers, `--changed` and a package's settings
//! hold for it as for any file.
use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};

use super::config::load_config;
use super::run::{RunOptions, RunResult, Tree, run_checks, run_with};
use crate::checks::finding::Severity;

const SHEET: &[u8] = b"a {\n  gap: 8px;\n}\n";

fn run(files: &[(&str, &[u8])], options: &RunOptions) -> RunResult {
    let nowhere = Path::new("/tidemark-stylesheets-test-nowhere");
    let blobs: BTreeMap<String, Vec<u8>> = files.iter().map(|(k, v)| ((*k).to_owned(), v.to_vec())).collect();
    run_with(nowhere, load_config(nowhere).unwrap(), Tree::Memory(&blobs), options).unwrap()
}

/// `file:line check`, sorted.
fn found(run: &RunResult) -> Vec<String> {
    let mut out: Vec<String> = run.findings.iter().map(|f| format!("{}:{} {}", f.file, f.line, f.check)).collect();
    out.sort();
    out
}

#[test]
fn a_stylesheet_is_counted_by_nothing_but_style_literals() {
    // Longer than `size` allows, and saying what `stubs` and `hidden-unicode` look for in code.
    let long = format!("/* TODO: fix\u{202e} */\na {{ gap: 8px }}\n{}", "b { color: red }\n".repeat(900));
    let source: (&str, &[u8]) = ("src/a.js", b"export const a = 1;\n");
    let page = b"<script>const a = ;</script>\n<style>p { gap: 2px }</style>\n";
    let with = run(&[source, ("src/a.css", long.as_bytes()), ("src/p.html", page)], &RunOptions::default());
    let without = run(&[source], &RunOptions::default());
    assert_eq!(found(&with), ["src/a.css:2 style-literals", "src/p.html:2 style-literals"]);
    assert_eq!((with.files, with.sources.len()), (without.files, without.sources.len()));
    assert_eq!(with.ran, without.ran);
    assert_eq!(with.floors, without.floors);
    assert_eq!(with.stylesheets, 2);
}

#[test]
fn exclude_tests_and_tooling_hold_for_a_stylesheet() {
    let files = [
        ("docs/a.css", SHEET),
        ("src/fixtures/a.css", SHEET),
        ("scripts/a.css", b"a { z-index: 5 }"),
        ("src/a.css", b"a { z-index: 5 }"),
        ("src/a.min.css", SHEET),
        ("node_modules/x/a.css", SHEET),
        ("src/bad.css", b"a { gap: 8px } \xff"),
    ];
    let got = run(&files, &RunOptions::default());
    let severities: Vec<(&str, Severity)> = got.findings.iter().map(|f| (f.file.as_str(), f.severity)).collect();
    assert_eq!(severities, [("scripts/a.css", Severity::Low), ("src/a.css", Severity::Medium)]);
}

#[test]
fn an_edited_stylesheet_is_read_with_changed_and_the_others_are_not() {
    let files = [("src/a.css", SHEET), ("src/b.css", SHEET), ("src/c.js", b"export const c = 1;\n".as_slice())];
    let changed = |rel: &str| Some(BTreeSet::from([rel.to_owned()]));
    let got = run(&files, &RunOptions { changed: changed("src/a.css"), ..RunOptions::default() });
    assert_eq!((found(&got), got.stylesheets), (vec!["src/a.css:2 style-literals".to_owned()], 1));
    let got = run(&files, &RunOptions { changed: changed("src/c.js"), ..RunOptions::default() });
    assert_eq!((found(&got).len(), got.stylesheets), (0, 0));
    // A run without the check that reads them has read none.
    let only = Some(vec!["size".to_owned()]);
    let got = run(&files, &RunOptions { only, changed: changed("src/a.css"), ..RunOptions::default() });
    assert_eq!((found(&got).len(), got.stylesheets), (0, 0));
}

#[test]
fn a_waiver_is_a_comment_on_the_declarations_line_or_alone_above_it() {
    let sheet = b"a {
  gap: 8px; /* tidemark: allow style-literals the logo's own grid */
  top: 8px;
  /* tidemark: allow style-literals the logo's own grid */
  left: 8px;
  width: 8px; /* tidemark: allow style-literals */
}
";
    let got = run(&[("src/a.css", sheet)], &RunOptions::default());
    // `top` is under another declaration's waiver, which is not its own.
    assert_eq!(found(&got), ["src/a.css:3 style-literals", "src/a.css:6 style-literals", "src/a.css:6 waivers"]);
    assert_eq!(got.waived.get("style-literals/size"), Some(&2));
}

struct Repo(PathBuf);
impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_package_sets_the_check_for_its_own_stylesheets() {
    let r = Repo(std::env::temp_dir().join(format!("tidemark-stylesheets-{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&r.0);
    let files = [
        (".tidemark/config.json", r#"{"packages": ["off", "pkg"]}"#),
        ("off/.tidemark/config.json", r#"{"checks": {"style-literals": false}}"#),
        (
            "pkg/.tidemark/config.json",
            r#"{"checks": {"style-literals": {"allow": ["8px"], "exclude": ["pkg/old/**"]}}}"#,
        ),
        ("a.css", "a { gap: 8px }"),
        ("off/a.css", "a { gap: 8px }"),
        ("pkg/a.css", "a { gap: 8px; top: 9px }"),
        ("pkg/old/a.css", "a { top: 9px }"),
        ("pkg/s.tsx", "const style = { top: 9 };\n"),
        ("z.css", "a { gap: 8px }"),
    ];
    for (rel, text) in files {
        let path = r.0.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    for threads in [1, 4] {
        let only = Some(vec!["style-literals".to_owned()]);
        let options = RunOptions { only, threads: NonZeroUsize::new(threads), ..RunOptions::default() };
        let got: Vec<String> = run_checks(&r.0, &options).unwrap().findings.into_iter().map(|f| f.file).collect();
        assert_eq!(got, ["pkg/s.tsx", "a.css", "pkg/a.css", "z.css"], "{threads} threads");
    }
}

const TOKENS: &[u8] = b":root { --t-a: #123456; --t-b: 1; --t-c: 1; --t-d: 1 }
.x { color: var(--t-a); order: var(--t-b); flex: var(--t-c); opacity: var(--t-d) }\n";

/// `file key message` of what `style-literals` finds.
fn told(run: &RunResult) -> Vec<String> {
    let mine = run.findings.iter().filter(|f| f.check == "style-literals");
    mine.map(|f| format!("{} {} {}", f.file, f.key, f.message.split(';').next().unwrap_or_default())).collect()
}

#[test]
fn a_token_is_defined_wherever_the_run_does_not_look() {
    // Each file that defines `--t-e` is excluded, a test's, or not among those edited (#146).
    let reads: (&str, &[u8]) = ("src/a.css", b"a { order: var(--t-e); color: #123456 }");
    let named = "src/a.css colour `color: #123456`: this is `--t-a`";
    let missing = "src/a.css --t-e `var(--t-e)`: nothing in the repository defines `--t-e` and there is no fallback, so the declaration has no effect";
    let edited = RunOptions { changed: Some(BTreeSet::from(["src/a.css".to_owned()])), ..RunOptions::default() };
    for options in [RunOptions::default(), edited] {
        for threads in [1, 4] {
            let options = RunOptions { threads: NonZeroUsize::new(threads), ..options.clone() };
            assert_eq!(told(&run(&[reads, ("src/t.css", TOKENS)], &options)), [missing, named]);
            for defines in ["docs/b.css", "src/fixtures/b.css", "src/b.min.css", "src/b.css", "src/b.less"] {
                let files = [reads, ("src/t.css", TOKENS), (defines, b":root { --t-e: 2 }")];
                assert_eq!(told(&run(&files, &options)), [named], "{defines}");
            }
        }
    }
}
