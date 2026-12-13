//! The checks of agent instructions read one list: the same instruction file, planted with
//! what each looks for, is found by all of them or by none.
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use super::FILES;
use crate::engine::run::{RunOptions, run_checks};

const CHECKS: [&str; 4] = ["doc-claims", "hidden-unicode", "agent-config", "agent-instructions"];

/// Instruction documents of every kind on the list, and two that are not on it.
const PLANTED: [&str; 12] = [
    "AGENTS.md",
    "pkg/AGENTS.md",
    "CLAUDE.md",
    "GEMINI.md",
    ".claude/skills/release/SKILL.md",
    ".claude/skills/release/references/steps.md",
    ".claude/agents/fixer.md",
    ".claude/commands/git/ship.md",
    ".github/copilot-instructions.md",
    ".github/instructions/rust.instructions.md",
    ".cursor/rules/style.md",
    "docs/notes.md",
];
const NOT_LISTED: [&str; 1] = ["docs/notes.md"];

struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Per check, the files it found something in.
fn found_by(files: &[&str]) -> Vec<(&'static str, BTreeSet<String>)> {
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::SeqCst);
    let repo = Repo(std::env::temp_dir().join(format!("tidemark-instructions-{}-{n}", std::process::id())));
    let _ = std::fs::remove_dir_all(&repo.0);
    // A stale path, a hidden tag character, a tool list that allows every
    // command and a dead import.
    let planted = "---\nallowed-tools: Bash\n---\n\nEdit `src/gone.ts`.\u{E0041}\n\n@lost/x.md\n";
    let config = r#"{ "exclude": [".claude/**"] }"#;
    let base = [(".tidemark/config.json", config), ("src/app.ts", "export {};\n")];
    let all = files.iter().map(|rel| (*rel, planted)).chain(base);
    for (rel, text) in all {
        let path = repo.0.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let options = RunOptions { only: Some(CHECKS.map(str::to_owned).to_vec()), ..RunOptions::default() };
    let run = run_checks(&repo.0, &options).unwrap();
    let by = |id: &str| run.findings.iter().filter(|f| f.check == id).map(|f| f.file.clone()).collect();
    CHECKS.map(|id| (id, by(id))).to_vec()
}

#[test]
fn every_check_reads_every_instruction_file_and_no_other() {
    let listed: BTreeSet<String> =
        PLANTED.iter().filter(|rel| !NOT_LISTED.contains(rel)).map(|rel| (*rel).to_owned()).collect();
    for (id, files) in found_by(&PLANTED) {
        assert_eq!(files, listed, "{id} reads a different list of instruction files");
    }
}

#[test]
fn every_glob_on_the_list_is_planted() {
    // A glob added to the list without a file planted for it is not compared.
    for glob in FILES.iter().filter(|g| g.ends_with(".md") || g.ends_with("/**")) {
        let globs = vec![(*glob).to_owned()];
        let planted = PLANTED.iter().any(|rel| crate::checks::glob::matches_any(rel, &globs));
        assert!(planted, "no file planted for {glob}");
    }
}
