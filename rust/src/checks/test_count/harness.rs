//! Runs one of the test checks over files given as text: shared by their tests.
use std::path::{Path, PathBuf};

use crate::checks::context::{Ctx, SourceFile};
use crate::checks::finding::{Finding, Scope};
use crate::checks::{Check, Output};
use crate::lang::pack_of;

/// A path holding `test` is a test file, as the default `tests` globs would have it.
pub fn source(rel: &str, text: &str) -> SourceFile {
    let pack = pack_of(rel).unwrap();
    let parsed = crate::lang::parse(pack, rel, text, std::time::Duration::from_secs(5));
    assert!(parsed.issues.is_empty(), "{rel} does not parse: {:?}", parsed.issues);
    SourceFile::new(PathBuf::from(rel), rel.to_owned(), pack, rel.contains("test"), Scope::Runtime, text.to_owned())
}

pub fn outputs(check: &dyn Check, settings: serde_json::Value, files: &[(&str, &str)]) -> Vec<Output> {
    let files: Vec<SourceFile> = files.iter().map(|(rel, text)| source(rel, text)).collect();
    let settings = settings.as_object().cloned().unwrap_or_default();
    assert_eq!(check.validate(&settings), Ok(()));
    check.run(&Ctx { root: Path::new("."), files: &files }, &settings)
}

pub fn findings(check: &dyn Check, settings: serde_json::Value, files: &[(&str, &str)]) -> Vec<Finding> {
    outputs(check, settings, files)
        .into_iter()
        .filter_map(|o| match o {
            Output::Finding(f) => Some(f),
            Output::Floor { .. } => None,
        })
        .collect()
}

/// `file:rule:key`, sorted: what the JavaScript's tests compared.
pub fn keys(found: &[Finding]) -> Vec<String> {
    let mut out: Vec<String> = found.iter().map(|f| format!("{}:{}:{}", f.file, f.rule, f.key)).collect();
    out.sort();
    out
}
