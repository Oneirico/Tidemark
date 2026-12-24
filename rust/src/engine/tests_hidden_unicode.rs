//! `hidden-unicode` over a tree on disk (#154): which files a run gives it,
//! and how a finding in one no pack reads is waived.
use std::collections::BTreeSet;
use std::path::PathBuf;

use super::run::{RunOptions, RunResult, run_checks};

struct Repo(PathBuf);
impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn repo(name: &str, files: &[(&str, &[u8])]) -> Repo {
    let r = Repo(std::env::temp_dir().join(format!("tidemark-hidden-{name}-{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&r.0);
    for (rel, bytes) in files {
        let path = r.0.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
    r
}

fn run(r: &Repo, options: RunOptions) -> RunResult {
    let only = Some(vec!["hidden-unicode".to_owned()]);
    run_checks(&r.0, &RunOptions { only, ..options }).unwrap()
}

/// `file:line rule`, sorted.
fn found(run: &RunResult) -> Vec<String> {
    let mut out: Vec<String> = run.findings.iter().map(|f| format!("{}:{} {}", f.file, f.line, f.rule)).collect();
    out.sort();
    out
}

const HIDDEN: &[u8] = "a: \u{202E}b\n".as_bytes();

#[test]
fn what_is_excluded_ignored_binary_or_too_large_is_not_read() {
    let config = br#"{"exclude": ["data/**"], "checks": {"hidden-unicode": {"exclude": ["seen/**"]}}}"#;
    let binary = [b"\x89PNG\0", HIDDEN].concat();
    let latin1 = [b"caf\xe9\n", HIDDEN].concat();
    let large = [HIDDEN, &vec![b'x'; 1024 * 1024]].concat();
    // Far past what is sniffed, and still text.
    let long = [&vec![b'\n'; 9_000], HIDDEN].concat();
    let files: [(&str, &[u8]); 11] = [
        (".tidemark/config.json", config),
        ("a.yml", HIDDEN),
        ("built.yml", HIDDEN),
        ("data/a.yml", HIDDEN),
        ("docs/a.md", HIDDEN),
        ("latin1.txt", &latin1),
        ("logo.png", &binary),
        ("long.txt", &long),
        ("node_modules/x/a.yml", HIDDEN),
        ("seen/a.yml", HIDDEN),
        ("large.txt", &large),
    ];
    let r = repo("read", &files);
    let all = ["a.yml:1 bidi", "built.yml:1 bidi", "latin1.txt:2 bidi", "long.txt:9001 bidi"];
    assert_eq!(found(&run(&r, RunOptions::default())), all);
    // What git ignores is outside `within`; an edit's run reads the edited.
    let within = files.iter().map(|(rel, _)| (*rel).to_owned()).filter(|rel| rel != "built.yml").collect();
    let kept = run(&r, RunOptions { within: Some(within), ..RunOptions::default() });
    assert_eq!(found(&kept), ["a.yml:1 bidi", "latin1.txt:2 bidi", "long.txt:9001 bidi"]);
    let changed = Some(BTreeSet::from(["a.yml".to_owned()]));
    assert_eq!(found(&run(&r, RunOptions { changed, ..RunOptions::default() })), ["a.yml:1 bidi"]);
}

#[test]
fn a_waiver_is_a_comment_of_the_file_it_is_in() {
    let allow = "tidemark: allow hidden-unicode the override this page is about";
    let page = format!("<p>\u{202E}a</p> <!-- {allow} -->\n<!-- {allow} -->\n<p>\u{202E}b</p>\n<p>\u{202E}c</p>\n");
    let yml = format!("a: \u{202E} # {allow}\n\n# {allow}\nb: \u{202E}\n\nc: \u{202E}\n");
    let css = format!("/* {allow} */\na {{ content: '\u{202E}' }}\nb {{ content: '\u{202E}' }}\n");
    let files: [(&str, &[u8]); 6] = [
        ("a.astro", page.as_bytes()),
        ("a.html", page.as_bytes()),
        ("a.svelte", page.as_bytes()),
        ("a.vue", page.as_bytes()),
        ("a.yml", yml.as_bytes()),
        ("a.css", css.as_bytes()),
    ];
    let run = run(&repo("waived", &files), RunOptions::default());
    assert_eq!(
        found(&run),
        ["a.astro:4 bidi", "a.css:3 bidi", "a.html:4 bidi", "a.svelte:4 bidi", "a.vue:4 bidi", "a.yml:6 bidi"]
    );
    assert_eq!(run.waived.get("hidden-unicode/bidi"), Some(&11));
}

#[test]
fn a_comment_that_ends_before_its_line_does_not_waive_the_next() {
    let page = "<!-- tidemark: allow hidden-unicode why --> <p>a</p> <!-- tidemark: allow hidden-unicode why -->\n<p>\u{202E}b</p>\n";
    let run = run(&repo("trailing", &[("a.html", page.as_bytes())]), RunOptions::default());
    assert_eq!(found(&run), ["a.html:2 bidi"]);
}
