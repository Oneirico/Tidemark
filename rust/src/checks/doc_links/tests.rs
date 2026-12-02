use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use super::{DocLinks, ID, slug};
use crate::checks::Check;
use crate::engine::run::{RunOptions, run_checks};

struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn findings(files: &[(&str, &str)], settings: &str) -> Vec<(String, String)> {
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::SeqCst);
    let repo = Repo(std::env::temp_dir().join(format!("tidemark-doc-links-{}-{n}", std::process::id())));
    let _ = std::fs::remove_dir_all(&repo.0);
    let config = format!(r#"{{ "checks": {{ "{ID}": {settings} }} }}"#);
    let base = [("src/app.ts", "export const a = 1;\n"), (".tidemark/config.json", config.as_str())];
    for (rel, text) in base.iter().chain(files) {
        let path = repo.0.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let options = RunOptions { only: Some(vec![ID.to_owned()]), ..RunOptions::default() };
    let run = run_checks(&repo.0, &options).unwrap();
    run.findings.into_iter().map(|f| (f.file, f.key)).collect()
}

fn keys(files: &[(&str, &str)]) -> Vec<String> {
    findings(files, "{}").into_iter().map(|(_, key)| key).collect()
}

const GUIDE: &str =
    "# The guide\n\n## Set up: once\n\n## Set up: once\n\n<a id=\"pinned\"></a>\n\n### `tidemark check` & CI ✓\n";

#[test]
fn a_link_to_nothing_fails() {
    let doc = "# A\n\nSee [gone](gone.md), [the code](../src/gone.ts), ![shot](shots/a.png),\n\
               [no heading](guide.md#nowhere) and [here](#nowhere-either).\n";
    let got = findings(&[("docs/a.md", doc), ("docs/guide.md", GUIDE)], "{}");
    let keys: Vec<&str> = got.iter().map(|(_, k)| k.as_str()).collect();
    assert_eq!(
        keys,
        [
            "missing-file:docs/gone.md",
            "missing-file:src/gone.ts",
            "missing-image:docs/shots/a.png",
            "missing-anchor:docs/guide.md#nowhere",
            "missing-anchor:docs/a.md#nowhere-either",
        ]
    );
    assert!(got.iter().all(|(file, _)| file == "docs/a.md"), "{got:?}");
}

#[test]
fn a_link_that_leads_somewhere_or_out_passes() {
    let doc = "# A\n\n## Local\n\n[guide](guide.md), [dir](../src/), [root](/src/app.ts), [code](../src/app.ts#L3),\n\
               [h](guide.md#the-guide), [h2](guide.md#set-up-once-1), [html](guide.md#pinned),\n\
               [code heading](guide.md#tidemark-check--ci-), [self](#local), [same](#a),\n\
               [web](https://example.org/x.md), [mail](mailto:a@b.c), [tpl](<{slug}.md>), `[code](gone.md)`.\n\n\
               ```md\n[fenced](gone.md)\n```\n";
    assert_eq!(keys(&[("docs/a.md", doc), ("docs/guide.md", GUIDE)]), Vec::<String>::new());
    let site = "# R\n\n[status](/api/status), [concepts](../getting-started/concepts), <someone@example.org>\n";
    let files = [
        ("site/docs/api/reference.md", site),
        ("site/docs/api/status.md", "# S\n"),
        ("site/docs/getting-started/concepts.mdx", "# C\n"),
    ];
    assert_eq!(keys(&files), Vec::<String>::new());
    // The nearest miss: an extensionless link to a page no folder has.
    assert_eq!(keys(&[files[0], ("a.md", "# A\n\n[x](/api/gone)\n")]).len(), 3, "and the site's two");
    let gitmodules = "[submodule \"libs/x\"]\n\tpath = libs/x\n\turl = u\n";
    assert_eq!(keys(&[("a.md", "# A\n\n[x](libs/x/README.md)\n"), (".gitmodules", gitmodules)]), Vec::<String>::new());
    // #169: a folder the walk skips holds files the tree does not list.
    let vendored = [("a.md", "# A\n\n[x](rust/vendor/g/LICENSE) [y](rust/gone.md)\n"), ("rust/vendor/g/LICENSE", "x")];
    assert_eq!(keys(&vendored), ["missing-file:rust/gone.md"]);
}

#[test]
fn ignored_documents_and_images_can_be_left_out() {
    let doc = "# A\n\n![shot](a.png) [gone](gone.md)\n";
    let files = [("docs/evidence/1/README.md", doc), ("docs/b.md", doc)];
    let got = findings(&files, r#"{ "ignore": ["docs/evidence/**"], "images": false }"#);
    assert_eq!(got, [("docs/b.md".to_owned(), "missing-file:docs/gone.md".to_owned())]);
}

#[test]
fn an_archived_change_is_history() {
    let config = r#"{ "documents": { "changes": { "dirs": ["changes/*"], "archived": ["changes/archive/*"] } } }"#;
    let doc = "# D\n\n[adr](../../docs/adr-1.md)\n";
    let files =
        [(".tidemark/config.json", config), ("changes/archive/2026-x/design.md", doc), ("changes/live/design.md", doc)];
    let got = keys(&files);
    assert_eq!(got.len(), 1, "only the live change's link: {got:?}");
    // No `documents.changes`: OpenSpec's archive is the archive.
    let files = [("openspec/changes/archive/2026-x/design.md", doc), ("openspec/changes/live/design.md", doc)];
    assert_eq!(keys(&files), ["missing-file:openspec/docs/adr-1.md"]);
}

#[test]
fn slugs_are_githubs() {
    assert_eq!(slug("Set up: once"), "set-up-once");
    assert_eq!(slug("`tidemark check` & CI ✓"), "tidemark-check--ci-");
    assert_eq!(slug("1. Über_alles — now"), "1-über_alles--now");
}

#[test]
fn a_misspelt_setting_is_refused() {
    for settings in [serde_json::json!({ "ignores": [] }), serde_json::json!({ "images": "no" })] {
        assert!(DocLinks.validate(settings.as_object().unwrap()).is_err(), "{settings}");
    }
}
