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
    // A fenced block in another language is neither prose nor commands.
    let fenced = "# A\n\n```text\nnode scripts/gone.mjs\n```\n";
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

const MAKEFILE: &str = ".PHONY: all test\nVERSION := 1\nall: build\n\tcc x\nbuild dist: src/app.ts\n\techo\n%.o: %.c\n";
const JUSTFILE: &str = "set shell := [\"bash\"]\n\n# lint\n@lint *args:\n    echo\nalias l := lint\nfmt: lint\n";
const CARGO: &str = "[package]\nname = \"gate\"\n\n[[bin]]\nname = \"gate-hook\"\npath = \"x.rs\"\n";

fn runners() -> [(&'static str, &'static str); 4] {
    [("Makefile", MAKEFILE), ("justfile", JUSTFILE), ("Cargo.toml", CARGO), ("src/bin/extra.rs", "fn main() {}\n")]
}

#[test]
fn a_command_the_repository_cannot_run_fails() {
    let readme = "# R\n\n```bash\n$ make gone && just gone\ncargo run --bin gone -- -v\nnode scripts/gone.mjs \\\n  --flag\n./gone.sh\nnpm run gone\n```\n\nOr `make nope`.\n";
    let mut files = runners().to_vec();
    files.push(("README.md", readme));
    let got = keys(&files);
    assert_eq!(
        got,
        [
            "missing-target:gone",
            "missing-recipe:gone",
            "missing-binary:gone",
            "missing-path:scripts/gone.mjs",
            "missing-path:gone.sh",
            "missing-script:gone",
            "missing-target:nope",
        ]
    );
}

#[test]
fn a_command_the_repository_can_run_or_that_is_not_its_own_passes() {
    let readme = "# R\n\n```sh\nmake all build dist VERSION=2 && just lint x && just l\ncargo run --bin gate-hook\ncargo run --bin extra\nnode scripts/build.mjs\npython -m http.server\nnpm install -g left-pad other-tool\nmake -C vendor gone\ncd elsewhere && ./gone.sh\ncat <<EOF\n./gone.sh\nEOF\n```\n\n```console\n$ npm run check\nnpm run gone (output, not a command)\n```\n\n```text\nmake gone\n```\n";
    let mut files = runners().to_vec();
    files.push(("README.md", readme));
    assert_eq!(keys(&files), Vec::<String>::new());
    // A span is a command only when it has one: `./x.mjs` alone is a value.
    let table = "# R\n\n| `CONFIG` | `./app.config.mjs` |\n|---|---|\n\nRun `npm install && npm run check`.\n";
    assert_eq!(keys(&[("README.md", table)]), Vec::<String>::new());
    // The nearest miss: the second command of a span is read.
    assert_eq!(keys(&[("README.md", "# R\n\nRun `npm ci && npm run gone`.\n")]), ["missing-script:gone"]);
    // No Makefile, justfile or crate: those runners are not judged.
    let bare = "# R\n\n```sh\nmake gone\njust gone\ncargo run --bin gone\n```\n";
    assert_eq!(keys(&[("README.md", bare)]), Vec::<String>::new());
}

#[test]
fn a_makefile_too_dynamic_to_read_judges_nothing() {
    let files = [("Makefile", "BINS := a b\n$(BINS):\n\tcc $@\n"), ("README.md", "# R\n\nRun `make a`.\n")];
    assert_eq!(keys(&files), Vec::<String>::new());
}

#[test]
fn a_diagram_naming_a_path_that_is_gone_fails() {
    let doc = "# Arch\n\n```mermaid\nflowchart LR\n  A[src/app.ts] --> B(\"src/gone.ts\")\n  C{Browser} --> D[Payment service]\n  click A \"src/old/x.ts\"\n```\n";
    assert_eq!(keys(&[("AGENTS.md", doc)]), ["missing-path:src/gone.ts", "missing-path:src/old/x.ts"]);
    // The nearest miss: the same labels in a block that is not a diagram.
    assert_eq!(keys(&[("AGENTS.md", &doc.replace("mermaid", "text"))]), Vec::<String>::new());
}

#[test]
fn a_name_said_to_be_absent_on_the_line_above_passes() {
    for absent in
        ["There is no\n`src/gone.ts` here.", "It is every product's\n[guide](x) or, without\n`src/gone.ts`, none."]
    {
        assert!(!keys(&[("AGENTS.md", absent)]).contains(&"missing-path:src/gone.ts".to_owned()), "{absent}");
    }
    for named in [
        "Is it slow? No.\n`src/gone.ts` is fast.",
        "- no\n- `src/gone.ts`",
        "| no |\n| `src/gone.ts` |",
        "Fast: no  \n`src/gone.ts`",
    ] {
        assert_eq!(keys(&[("AGENTS.md", named)]), ["missing-path:src/gone.ts"], "{named}");
    }
}
