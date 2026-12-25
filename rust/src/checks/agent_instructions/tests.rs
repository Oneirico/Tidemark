use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use super::{AgentInstructions, ID};
use crate::checks::Check;
use crate::engine::run::{RunOptions, run_checks};

struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `file:line key` of each finding, and `file measure` of each `size` one.
fn findings_with(files: &[(&str, &str)], settings: &str) -> Vec<String> {
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::SeqCst);
    let repo = Repo(std::env::temp_dir().join(format!("tidemark-agent-instructions-{}-{n}", std::process::id())));
    let _ = std::fs::remove_dir_all(&repo.0);
    // As in a repository that keeps its agent files out of the code checks.
    let config = format!(r#"{{ "exclude": [".claude/**"], "checks": {{ "{ID}": {settings} }} }}"#);
    let base =
        [("src/app.ts", "export {};\n"), ("docs/here.md", "# Here\n"), (".tidemark/config.json", config.as_str())];
    for (rel, text) in base.iter().chain(files) {
        let path = repo.0.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let options = RunOptions { only: Some(vec![ID.to_owned()]), ..RunOptions::default() };
    let run = run_checks(&repo.0, &options).unwrap();
    let show = |f: &crate::checks::finding::Finding| match f.measure {
        Some(m) => format!("{}:{} {} {m}", f.file, f.line, f.key),
        None => format!("{}:{} {}", f.file, f.line, f.key),
    };
    run.findings.iter().map(show).collect()
}

fn findings(files: &[(&str, &str)]) -> Vec<String> {
    findings_with(files, "{}")
}

const NONE: [&str; 0] = [];

#[test]
fn an_import_the_tree_does_not_have_fails() {
    let claude =
        "# Memory\n\n@AGENTS.md\n@docs/gone.md\n\nSee @docs/here.md, then @../outside.md and @./rules/gone.md.\n";
    assert_eq!(
        findings(&[("CLAUDE.md", claude), ("AGENTS.md", "# Agents\n")]),
        ["CLAUDE.md:4 dead-import:docs/gone.md", "CLAUDE.md:6 dead-import:rules/gone.md"]
    );
    // From the importing file's own folder.
    let nested = "@guide.md and @../AGENTS.md\n";
    assert_eq!(
        findings(&[("pkg/CLAUDE.md", nested), ("AGENTS.md", "# A\n")]),
        ["pkg/CLAUDE.md:1 dead-import:pkg/guide.md"]
    );
}

#[test]
fn an_email_a_mention_or_code_is_not_an_import() {
    let doc = "# Agents\n\nMail ops@example.org or ask @team and @org/maintainers.\nInstall @types/node@20, pin @1.2.3, see @~/.claude/me.md.\nIn code: `@docs/gone.md`.\n\n```md\n@docs/gone.md\n```\n";
    assert_eq!(findings(&[("AGENTS.md", doc)]), NONE);
}

#[test]
fn a_template_placeholder_fails() {
    let doc = "# <Project name>\n\nThis is <describe what it does>.\n\nTODO\n\n## Stack\n\n- TBD\n\nTODO: describe the stack\n";
    assert_eq!(
        findings(&[("AGENTS.md", doc)]),
        [
            "AGENTS.md:1 placeholder:<Project name>",
            "AGENTS.md:3 placeholder:<describe what it does>",
            "AGENTS.md:5 placeholder:TODO",
            "AGENTS.md:9 placeholder:TBD",
            "AGENTS.md:11 placeholder:TODO: describe the stack",
        ]
    );
}

#[test]
fn a_tag_a_type_or_a_todo_in_prose_is_not_a_placeholder() {
    let doc = "# Agents\n\nLeave no TODO comments; TBD items go in issues.<br>\nReturn a `Vec<T>` or Vec<T>, link <https://example.org>, <a href=\"x\">here</a>.\n\n<details>\n<summary>More</summary>\n</details>\n\n```html\n<div class=\"x\"><project name></div>\n```\n";
    assert_eq!(findings(&[("AGENTS.md", doc)]), NONE);
}

#[test]
fn what_is_loaded_at_start_up_is_measured_with_its_imports() {
    let claude = "@AGENTS.md\n@docs/rules.md\n";
    let agents = "# Agents\n\nRules: @docs/rules.md\n";
    let rules = "# Rules\n\nBack to @../CLAUDE.md\n";
    let total = claude.len() + agents.len() + rules.len();
    let files = [("CLAUDE.md", claude), ("AGENTS.md", agents), ("docs/rules.md", rules)];
    // A cycle is measured once, and a file imported twice counted once.
    assert_eq!(
        findings_with(&files, r#"{ "maxBytes": 10 }"#),
        [
            format!("AGENTS.md:1 size {}", agents.len() + rules.len() + claude.len()),
            format!("CLAUDE.md:1 size {total}")
        ]
    );
    assert_eq!(findings_with(&files, &format!(r#"{{ "maxBytes": {total} }}"#)), NONE);
    // A skill is loaded when asked for, not at start-up.
    let skill = format!("---\nname: x\n---\n{}\n", "x".repeat(100));
    assert_eq!(findings_with(&[(".claude/skills/x/SKILL.md", &skill)], r#"{ "maxBytes": 10 }"#), NONE);
}

#[test]
fn settings_are_checked() {
    let check = |v: serde_json::Value| AgentInstructions.validate(v.as_object().unwrap());
    assert_eq!(check(serde_json::json!({ "maxBytes": 4096, "roots": ["AGENTS.md"], "instructionFiles": [] })), Ok(()));
    assert!(check(serde_json::json!({ "maxBytes": 0 })).is_err());
    assert!(check(serde_json::json!({ "limit": 1 })).is_err());
}

#[test]
fn a_placeholder_wrapped_over_lines_fails_where_it_opens() {
    let doc = "# Agents\n\nBuild it.\nThis is <the\nproject name> and\n- <what it\n  does>.\n";
    assert_eq!(
        findings(&[("AGENTS.md", doc)]),
        ["AGENTS.md:4 placeholder:<the project name>", "AGENTS.md:6 placeholder:<what it does>"]
    );
    let waived = "# Agents\n\nThis is <the <!-- tidemark: allow agent-instructions filled in by the installer -->\n\nIt is <a\nname>. <!-- none -->\n";
    assert_eq!(findings(&[("AGENTS.md", waived)]), ["AGENTS.md:5 placeholder:<a name>"]);
    let above =
        "# Agents\n\n<!-- tidemark: allow agent-instructions filled in by the installer -->\nIt is <a\nname>.\n";
    assert_eq!(findings(&[("AGENTS.md", above)]), NONE);
}

#[test]
fn an_angle_bracket_that_another_paragraph_or_code_closes_opens_no_placeholder() {
    for doc in [
        "When it is <the\n\nname> it.\n",
        "When it is <the  \nname> it.\n",
        "- it is <the\n- name> it\n",
        "| <the |\n| name> |\n",
        "Run `x --id <the\nname>` now.\n",
        "<a\nhref=\"x\">y</a>\n",
        "```\n<the\nname>\n```\n",
    ] {
        assert_eq!(findings(&[("AGENTS.md", doc)]), NONE, "{doc}");
    }
}
