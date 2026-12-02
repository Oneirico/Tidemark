use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use super::{DocClaims, ID};
use crate::checks::Check;
use crate::engine::run::{RunOptions, run_checks};

struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const DOCUMENTS: &str = r#"{ "decisions": { "files": ["docs/arch/*.md"] }, "specs": ["specs/**/*.md"],
  "changes": { "dirs": ["changes/*"] }, "homes": { "files": ["**/*.md"], "generated": ["docs/gen/*.md"] } }"#;

/// The tree: a source file, a package.json, the config, and `files`.
fn findings(files: &[(&str, &str)], settings: &str) -> Vec<(String, String)> {
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::SeqCst);
    let repo = Repo(std::env::temp_dir().join(format!("tidemark-doc-claims-{}-{n}", std::process::id())));
    let _ = std::fs::remove_dir_all(&repo.0);
    let config = format!(r#"{{ "documents": {DOCUMENTS}, "checks": {{ "{ID}": {settings} }} }}"#);
    let base = [
        ("src/app.ts", "export const a = 1;\n"),
        ("scripts/build.mjs", "export {};\n"),
        ("package.json", r#"{ "scripts": { "check": "x" }, "dependencies": { "left-pad": "1" } }"#),
        (".tidemark/config.json", config.as_str()),
    ];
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

const STALE: &str = "# Agents\n\nBuild with `scripts/gone.mjs`, gate with `npm run gone`, and edit `src/gone.ts`.\n";

#[test]
fn an_agent_file_naming_what_is_gone_fails() {
    let got = findings(&[("AGENTS.md", STALE)], "{}");
    assert_eq!(
        got,
        [
            ("AGENTS.md".to_owned(), "missing-path:scripts/gone.mjs".to_owned()),
            ("AGENTS.md".to_owned(), "missing-script:gone".to_owned()),
            ("AGENTS.md".to_owned(), "missing-path:src/gone.ts".to_owned()),
        ]
    );
    for file in ["CLAUDE.md", "README.md", "pkg/AGENTS.md", ".claude/skills/x/SKILL.md", "specs/auth/spec.md"] {
        assert_eq!(keys(&[(file, STALE)]).len(), 3, "{file} is read");
    }
}

#[test]
fn what_exists_is_removed_or_is_not_a_name_passes() {
    let doc = "# Agents\n\n`node scripts/build.mjs` builds, `npm run check` gates, `src/app.ts` is the entry,\n\
               `npm install left-pad` pads. Use `path/to/file`, a `word`, and `and/or`.\n\n\
               `src/old.ts` was removed.\n\n## Retired scripts\n\n`npm run lint` and `scripts/lint.mjs`.\n";
    assert_eq!(keys(&[("AGENTS.md", doc)]), Vec::<String>::new());
    // Said to be absent, or another repository's.
    let disowned = "# A\n\nNo `src/modules/`, no `src/playbook/`; every product's `src/kb/org/` is copied from here.\n";
    assert_eq!(keys(&[("AGENTS.md", disowned)]), Vec::<String>::new());
    // The nearest miss: a word that is not a negation or a possessive.
    assert_eq!(keys(&[("AGENTS.md", "# A\n\nNote `src/playbook/` and its `src/gone.ts`.\n")]).len(), 2);
    // A fenced block is commands, not prose.
    let fenced = "# A\n\n```sh\nnode scripts/gone.mjs\n```\n";
    assert_eq!(keys(&[("README.md", fenced)]), Vec::<String>::new());
}

#[test]
fn decisions_changes_changelogs_generated_and_other_docs_are_not_read() {
    for file in [
        "docs/arch/adr-1.md",
        "changes/add-x/specs/a.md",
        "CHANGELOG.md",
        "docs/gen/api.md",
        "docs/notes.md",
        "docs/evidence/12/README.md",
    ] {
        assert_eq!(keys(&[(file, STALE)]), Vec::<String>::new(), "{file} is not read");
    }
}

#[test]
fn the_files_setting_replaces_the_default() {
    let files = [("docs/guide.md", STALE), ("AGENTS.md", STALE)];
    let got = findings(&files, r#"{ "files": ["docs/*.md"] }"#);
    assert!(got.iter().all(|(file, _)| file == "docs/guide.md") && got.len() == 3, "{got:?}");
}

#[test]
fn a_misspelt_setting_is_refused() {
    let settings = serde_json::json!({ "file": ["a.md"] });
    assert!(DocClaims.validate(settings.as_object().unwrap()).is_err());
    let settings = serde_json::json!({ "files": "a.md" });
    assert!(DocClaims.validate(settings.as_object().unwrap()).is_err());
}
