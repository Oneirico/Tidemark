//! Which test ran each line (#106), for the layers that record it. LCOV
//! cannot say: it adds every test's hits up. Two collectors can:
//!
//!   `contexts`  coverage.py's JSON report written with `--show-contexts`,
//!               from a run with `--cov-context=test` (pytest-cov) or
//!               `dynamic_context = test_function`. The SQLite data file
//!               itself is not read: that would need a SQLite reader.
//!   `v8`        a directory of V8 coverage files, one per test (see `v8`).
//!
//! What a layer names and Tidemark cannot use is an error, never a pass: a
//! report without contexts, or whose tests none of the repository's are,
//! would otherwise read as code no test pads.
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::padding::Index;
use super::{rel_of, v8};
use crate::checks::context::SourceFile;
use crate::engine::Error;
use crate::engine::config::{CoverageSettings, PerTest};

/// Per judged file, per line (1-based): the tests that ran it, by id as the
/// collector wrote it.
pub type Ran = BTreeMap<String, BTreeMap<u32, BTreeSet<String>>>;

/// Every layer's per-test coverage, merged: a test is a test whichever layer ran it.
pub(super) fn read(
    root: &Path,
    roots: &[PathBuf],
    settings: &CoverageSettings,
    judged: &HashMap<&str, &SourceFile>,
    index: &Index,
) -> Result<Ran, Error> {
    let resolve = |path: &str| rel_of(roots, path).and_then(|rel| judged.get(rel.as_str()).copied());
    let mut out = Ran::new();
    for layer in &settings.layers {
        let fail = |m: String| Error::Coverage(format!("coverage.layers.{}.tests: {m}", layer.name));
        let mut ran = Ran::new();
        match &layer.tests {
            None => continue,
            Some(PerTest::Contexts(paths)) => {
                for path in paths {
                    let text = std::fs::read_to_string(root.join(path)).map_err(|e| fail(format!("{path}: {e}")))?;
                    contexts(&text, &resolve, &mut ran).map_err(|m| fail(format!("{path}: {m}")))?;
                }
            }
            Some(PerTest::V8(dir)) => {
                v8::read_dir(&root.join(dir), &resolve, &mut ran).map_err(|m| fail(format!("{dir}: {m}")))?
            }
        }
        let ids: BTreeSet<&String> = ran.values().flat_map(|lines| lines.values().flatten()).collect();
        let Some(first) = ids.first() else {
            return Err(fail("no line of a source file Tidemark reads ran under a test's name".to_owned()));
        };
        if !ids.iter().any(|id| index.free(id).is_some()) {
            return Err(fail(format!("names no test Tidemark reads (the first is \"{first}\")")));
        }
        for (rel, lines) in ran {
            let file = out.entry(rel).or_default();
            for (line, tests) in lines {
                file.entry(line).or_default().extend(tests);
            }
        }
    }
    Ok(out)
}

/// coverage.py's `files.<path>.contexts`: line → the contexts that ran it.
/// The empty context is the run's static one, which names no test.
fn contexts<'a>(text: &str, resolve: &dyn Fn(&str) -> Option<&'a SourceFile>, into: &mut Ran) -> Result<(), String> {
    let report: Value = serde_json::from_str(text).map_err(|e| format!("not JSON: {e}"))?;
    let files = report.get("files").and_then(Value::as_object).ok_or("not coverage.py's JSON report: no files")?;
    if report.pointer("/meta/show_contexts") != Some(&Value::Bool(true)) {
        return Err("written without --show-contexts: it says no line's test".to_owned());
    }
    for (path, data) in files {
        let Some(file) = resolve(path) else { continue };
        let lines = data.get("contexts").and_then(Value::as_object).ok_or(format!("{path}: no contexts"))?;
        for (line, names) in lines {
            let n: u32 = line.parse().map_err(|_| format!("{path}: line {line:?} is not a number"))?;
            let names = names.as_array().ok_or(format!("{path}: line {line}: contexts are not a list"))?;
            let tests = names.iter().filter_map(Value::as_str).filter(|c| !c.is_empty());
            let at = into.entry(file.rel.clone()).or_default().entry(n).or_default();
            at.extend(tests.map(str::to_owned));
        }
    }
    Ok(())
}
