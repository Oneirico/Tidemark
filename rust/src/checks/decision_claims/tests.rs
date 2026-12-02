use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use super::claims::{self, Registry, What};
use super::{DecisionClaims, ID};
use crate::checks::Check;
use crate::engine::run::{RunOptions, run_checks};
use crate::lang::markdown;

struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const CONFIG: &str = r#"{ "documents": { "decisions": { "files": ["docs/arch/adr-*.md"] } } }"#;

const MANIFESTS: [(&str, &str); 5] = [
    ("package.json", r#"{ "scripts": { "check": "x" }, "devDependencies": { "@types/node": "1" } }"#),
    ("tools/package.json", r#"{ "dependencies": { "left-pad": "1" } }"#),
    (
        "Cargo.toml",
        "[package]\nname = \"gate\"\n\n[dependencies]\nserde_json = \"1\"\nfoo = { package = \"real-foo\" }\n\n[dependencies.regex]\nversion = \"1\"\n",
    ),
    ("pyproject.toml", "[project]\ndependencies = [\n  \"Requests[socks]>=2\",\n]\n"),
    ("requirements-dev.txt", "# tools\npytest==8\n-r base.txt\n"),
];

/// The tree: a source file, the manifests, the config, and `files`.
fn findings(files: &[(&str, &str)], settings: &str) -> Vec<(String, String)> {
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::SeqCst);
    let repo = Repo(std::env::temp_dir().join(format!("tidemark-claims-{}-{n}", std::process::id())));
    let _ = std::fs::remove_dir_all(&repo.0);
    let config = CONFIG.replace("} } }", &format!("}} }}, \"checks\": {{ \"{ID}\": {settings} }} }}"));
    let base = [("src/app.ts", "export const a = 1;\n"), (".tidemark/config.json", config.as_str())];
    for (rel, text) in base.iter().chain(&MANIFESTS).chain(files) {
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

fn record(decision: &str) -> String {
    format!(
        "# ADR-0001\n\n**Status:** Accepted\n\n## 1. Context\n\nWe had `src/old.ts`.\n\n## 2. Decision\n\n{decision}\n\n## 3. Options considered\n\nWe rejected `npm install moment` and `src/rejected.ts`.\n"
    )
}

#[test]
fn a_removed_package_script_and_path_fail() {
    let adr = record(
        "We pad with [`left-pad`](https://www.npmjs.com/package/left-pad), add it with `npm install is-odd`,\n\
         run `npm run lint`, and keep the code in `src/gone.ts`. See [the guide](../guide.md).",
    );
    let got = findings(&[("docs/arch/adr-0001-x.md", &adr)], "{}");
    let keys: Vec<&str> = got.iter().map(|(_, k)| k.as_str()).collect();
    assert_eq!(keys, ["missing-package:is-odd", "missing-script:lint", "missing-path:src/gone.ts"]);
    assert!(got.iter().all(|(file, _)| file == "docs/arch/adr-0001-x.md"), "{got:?}");
}

#[test]
fn what_exists_passes_and_only_the_decision_is_read() {
    // Context and Options considered name what is gone and what was rejected.
    let adr = record(
        "`npm run check` gates `src/app.ts` (from here, `../../src`).\n\
         We add `left-pad@1.3` with `npm i -D left-pad`, `@types/node`, `cargo add serde_json regex --features std`,\n\
         `cargo add real_foo`, `pip install requests pytest`, and [serde_json](https://crates.io/crates/serde_json).\n\
         `npm install -g gone-tool` is a global tool; see [ADR-2](adr-0002-y.md#context).",
    );
    let other = "# ADR-0002\n\n**Status:** Accepted\n";
    assert_eq!(keys(&[("docs/arch/adr-0001-x.md", &adr), ("docs/arch/adr-0002-y.md", other)]), Vec::<String>::new());
}

#[test]
fn a_renamed_path_linked_to_its_new_name_passes() {
    let adr = record("The entry point `src/main.ts` was renamed to [`src/app.ts`](../../src/app.ts).");
    assert_eq!(keys(&[("docs/arch/adr-0001-x.md", &adr)]), Vec::<String>::new());
    // The nearest misses: a link to what does not exist either, and a link before the old name.
    let adr = record("The entry point `src/main.ts` was renamed to [`src/new.ts`](../../src/new.ts).");
    assert_eq!(keys(&[("docs/arch/adr-0001-x.md", &adr)]), ["missing-path:src/main.ts", "missing-path:src/new.ts"]);
    let adr = record("See [the app](../../src/app.ts). The entry point is `src/main.ts`.");
    assert_eq!(keys(&[("docs/arch/adr-0001-x.md", &adr)]), ["missing-path:src/main.ts"]);
}

#[test]
fn a_name_the_decision_removes_passes() {
    let adr = record(
        "### 2.1 The lint script is removed\n\n`npm run lint` goes, with `src/lint.ts`.\n\n### 2.2 Kept\n\n`npm run fmt` stays.",
    );
    assert_eq!(keys(&[("docs/arch/adr-0001-x.md", &adr)]), ["missing-script:fmt"]);
}

#[test]
fn only_a_standing_record_is_read() {
    for status in ["Proposed", "Superseded by ADR-0002", "Rejected", "Deprecated"] {
        let adr = record("Run `npm run lint`.").replace("Accepted", status);
        assert_eq!(keys(&[("docs/arch/adr-0001-x.md", &adr)]), Vec::<String>::new(), "{status}");
    }
    let adr = record("Run `npm run lint`.").replace("**Status:** Accepted\n", "");
    assert_eq!(keys(&[("docs/arch/adr-0001-x.md", &adr)]), ["missing-script:lint"], "no status: it stands");
    // A record the globs do not name is not a decision.
    assert_eq!(keys(&[("docs/notes.md", &record("Run `npm run lint`."))]), Vec::<String>::new());
}

#[test]
fn what_only_looks_like_a_path_is_not_a_claim() {
    let adr = record(
        "Reads `and/or`, `text/plain`, `owner/repo`, `fixtures/…`, `src/**/*.ts`, `src/<name>.ts`,\n\
         `/usr/bin/env`, `https://example.org/a/b`, and calls `serde.Serialize`.",
    );
    assert_eq!(keys(&[("docs/arch/adr-0001-x.md", &adr)]), Vec::<String>::new());
    // The nearest miss: a path whose first folder is in the tree.
    assert_eq!(keys(&[("docs/arch/adr-0001-x.md", &record("Reads `src/plain.ts`."))]), ["missing-path:src/plain.ts"]);
}

#[test]
fn a_submodule_holds_its_own_tree() {
    let adr = record("The engine lives in `libs/engine/src` and [here](../../libs/engine).");
    let gitmodules = "[submodule \"libs/engine\"]\n\tpath = libs/engine\n\turl = x\n";
    let tree = [("docs/arch/adr-0001-x.md", adr.as_str()), ("libs/README.md", "x")];
    assert_eq!(keys(&tree), ["missing-path:libs/engine/src"]);
    let with = [tree[0], tree[1], (".gitmodules", gitmodules)];
    assert_eq!(keys(&with), Vec::<String>::new());
}

#[test]
fn a_folder_the_walk_skips_holds_what_it_holds() {
    // #169: the walk does not enter `vendor`, so its files are not listed.
    let adr = record("The grammars are in `rust/vendor/` and `rust/vendor/g/src`; `rust/gone/` is not.");
    let tree = [("docs/arch/adr-0001-x.md", adr.as_str()), ("rust/vendor/g/src/a.c", "x"), ("rust/a.rs", "x")];
    assert_eq!(keys(&tree), ["missing-path:rust/gone"]);
}

#[test]
fn a_key_is_read_from_the_config_files_it_is_given() {
    let adr = record("Set `gate.limits.lines` and `gate.limits.depth`; call `serde.Serialize`.");
    let files =
        [("docs/arch/adr-0001-x.md", adr.as_str()), ("conf/app.json", r#"{ "gate": { "limits": { "lines": 4 } } }"#)];
    let got: Vec<String> = findings(&files, r#"{ "keys": ["conf/*.json"] }"#).into_iter().map(|(_, k)| k).collect();
    assert_eq!(got, ["missing-key:gate.limits.depth"]);
    assert_eq!(keys(&files), Vec::<String>::new(), "no key files: a dotted name is not a claim");
}

#[test]
fn the_sections_setting_names_the_decision() {
    let adr = "# X\n\n## Outcome\n\nRun `npm run lint`.\n\n## Decision\n\nRun `npm run check`.\n";
    let got = findings(&[("docs/arch/adr-0001-x.md", adr)], r#"{ "sections": ["Outcome"] }"#);
    assert_eq!(got.into_iter().map(|(_, k)| k).collect::<Vec<_>>(), ["missing-script:lint"]);
}

#[test]
fn a_misspelt_setting_is_refused() {
    let settings = serde_json::json!({ "section": ["Decision"] });
    assert!(DecisionClaims.validate(settings.as_object().unwrap()).is_err());
    let settings = serde_json::json!({ "sections": "Decision" });
    assert!(DecisionClaims.validate(settings.as_object().unwrap()).is_err());
}

#[test]
fn install_commands_name_packages_not_their_flags() {
    let block = |text: &str| markdown::read(text).blocks.into_iter().next().unwrap();
    let names = |text: &str| -> Vec<(What, String)> {
        claims::of(&block(text), "docs").into_iter().map(|c| (c.what, c.name)).collect()
    };
    let npm = |n: &str| (What::Package(Registry::Npm), n.to_owned());
    let cargo = |n: &str| (What::Package(Registry::Cargo), n.to_owned());
    let python = |n: &str| (What::Package(Registry::Python), n.to_owned());
    assert_eq!(names("`pnpm add -D @scope/pkg@2 left-pad@1`"), [npm("@scope/pkg"), npm("left-pad")]);
    assert_eq!(names("`cargo add serde -F derive --rename x`"), [cargo("serde")]);
    assert_eq!(names("`python -m pip install 'requests[socks]>=2' ./local`"), [python("requests")]);
    assert_eq!(names("`pip install -r requirements.txt`"), []);
    assert_eq!(names("`yarn run build:prod`"), [(What::Script, "build:prod".to_owned())]);
    assert_eq!(names("`npm ci`"), []);
}
