//! A throwaway repository for the tests of the checks over `text`: files on
//! disk (an `.env.example`, a config, an instruction file), the source files
//! among them given to the check as the engine would.
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use crate::checks::context::{Ctx, SourceFile};
use crate::checks::finding::{Finding, Scope};
use crate::checks::{Check, Output};
use crate::lang::pack_of;

pub struct Repo(pub PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn repo(files: &[(&str, &str)]) -> Repo {
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::SeqCst);
    let root = std::env::temp_dir().join(format!("tidemark-text-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    for (rel, text) in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    Repo(root)
}

/// `check` over `files` with `settings` (a JSON object). A test file is one
/// named `*.test.*` or under `test/`; tooling is under `dev/`.
pub fn run(check: &dyn Check, files: &[(&str, &str)], settings: serde_json::Value) -> Vec<Finding> {
    let repo = repo(files);
    let sources: Vec<SourceFile> = files
        .iter()
        .filter_map(|(rel, text)| {
            let pack = pack_of(rel)?;
            let is_test = rel.contains(".test.") || rel.starts_with("test/");
            let scope = if rel.starts_with("dev/") { Scope::Tooling } else { Scope::Runtime };
            Some(SourceFile::new(repo.0.join(rel), (*rel).to_owned(), pack, is_test, scope, (*text).to_owned()))
        })
        .collect();
    let settings = settings.as_object().cloned().unwrap_or_default();
    check.validate(&settings).unwrap();
    let ctx = Ctx { root: &repo.0, files: &sources };
    check
        .run(&ctx, &settings)
        .into_iter()
        .filter_map(|o| match o {
            Output::Finding(f) => Some(f),
            Output::Floor { .. } => None,
        })
        .collect()
}

/// `file:rule@line:severity` for each finding, sorted.
pub fn summary(found: &[Finding]) -> Vec<String> {
    let mut out: Vec<String> =
        found.iter().map(|f| format!("{}:{}@{}:{}", f.file, f.rule, f.line, f.severity.as_str())).collect();
    out.sort();
    out
}
