//! `coverage/padded` (#106): a function every test that runs it leaves
//! unchecked — each one asserts nothing, or only what cannot fail usefully,
//! by `test-assertions`' own reading. Such a suite raises the coverage figure
//! and constrains nothing.
//!
//! Judged only where it can be: a function an unmeasured layer (no per-test
//! data) also runs may be checked there, so it is no finding, and the report
//! names the unmeasured layers instead. A test id no test file Tidemark reads
//! answers to may assert, so it is no padding either. A function's own first
//! line is left out: a `def` or `function` line runs when its module loads,
//! under whichever test loaded it, not when the function is called.
use std::collections::{BTreeMap, BTreeSet};

use super::{CHECK, Mask, owner};
use crate::checks::context::SourceFile;
use crate::checks::finding::{Finding, Severity};
use crate::checks::test_assertions::{Imported, assertion_free, configured};
use crate::lang::functions::Function;

/// Every named test Tidemark reads, and whether it asserts nothing.
pub(super) struct Index {
    tests: Vec<(String, String, bool)>,
}

impl Index {
    pub(super) fn new(sources: &[&SourceFile], settings: &serde_json::Map<String, serde_json::Value>) -> Index {
        let imported = Imported::of(sources, &configured(settings), 1);
        let tests = sources.iter().filter(|f| f.is_test).flat_map(|f| {
            assertion_free(f, settings, &imported).into_iter().map(|(name, free)| (f.rel.clone(), name, free))
        });
        Index { tests: tests.collect() }
    }

    /// Whether the test a collector calls `id` asserts nothing; `None` when
    /// no test answers to it. Two tests of one name in one file (in two
    /// `describe`s) are padding only if both are.
    pub(super) fn free(&self, id: &str) -> Option<bool> {
        let (hint, name) = split(id);
        let mut hits = self.tests.iter().filter(|(rel, n, _)| *n == name && hint.holds(rel)).peekable();
        hits.peek()?;
        Some(hits.all(|(_, _, free)| *free))
    }
}

/// Where a test id says its test lives.
enum Hint<'a> {
    /// `tests/test_a.py::test_x`, a V8 file's `test/a.test.js::name`.
    Path(&'a str),
    /// coverage.py's `test_function` context: `tests.test_a.TestA.test_x`.
    Module(&'a str),
    Nowhere,
}

impl Hint<'_> {
    fn holds(&self, rel: &str) -> bool {
        match self {
            Hint::Path(p) => {
                let p = crate::engine::uri::forward(p);
                let p: &str = &p;
                let p = p.strip_prefix("file://").unwrap_or(p).strip_prefix("./").unwrap_or(p);
                p == rel || rel.ends_with(&format!("/{p}")) || p.ends_with(&format!("/{rel}"))
            }
            Hint::Module(m) => {
                let module = rel.rsplit_once('.').map_or(rel, |(stem, _)| stem).replace('/', ".");
                let class = m.rsplit_once('.').map(|(outer, _)| outer);
                [Some(*m), class]
                    .into_iter()
                    .flatten()
                    .any(|q| module == q || module.ends_with(&format!(".{q}")) || q.ends_with(&format!(".{module}")))
            }
            Hint::Nowhere => true,
        }
    }
}

/// A test id's place and its innermost name: pytest's `|run` phase and a
/// parametrised test's `[case]` dropped.
fn split(id: &str) -> (Hint<'_>, &str) {
    let phases = ["run", "setup", "teardown"];
    let id = id.rsplit_once('|').filter(|(_, p)| phases.contains(p)).map_or(id, |(rest, _)| rest);
    if let Some((file, rest)) = id.split_once("::") {
        let name = rest.rsplit("::").next().unwrap_or(rest);
        let name = if file.ends_with(".py") { name.split('[').next().unwrap_or(name) } else { name };
        (Hint::Path(file), name)
    } else if !id.contains(char::is_whitespace)
        && let Some((module, name)) = id.rsplit_once('.')
    {
        (Hint::Module(module), name)
    } else {
        (Hint::Nowhere, id)
    }
}

/// What ran one file's lines: by which test, and in which layers.
pub(super) struct Runs<'a> {
    /// Per line, the layers that ran it.
    pub lines: &'a BTreeMap<u32, Mask>,
    /// Per line, the tests that ran it, from the layers with per-test data.
    pub by_test: &'a BTreeMap<u32, BTreeSet<String>>,
    /// The layers with no per-test data: what one of them runs may be checked there.
    pub unmeasured: Mask,
}

/// One finding per named function only assertion-free tests run.
pub(super) fn judge(file: &SourceFile, named: &[Function], runs: &Runs, index: &Index) -> Vec<Finding> {
    let body = |line: &u32| {
        let row = usize::try_from(line.saturating_sub(1)).ok()?;
        owner(named, row).filter(|i| named.get(*i).is_some_and(|f| f.span.start_line != row))
    };
    let mut tests: BTreeMap<usize, BTreeSet<&str>> = BTreeMap::new();
    for (i, by) in runs.by_test.iter().filter_map(|(line, by)| Some((body(line)?, by))) {
        tests.entry(i).or_default().extend(by.iter().map(String::as_str));
    }
    let elsewhere: BTreeSet<usize> =
        runs.lines.iter().filter(|(_, m)| **m & runs.unmeasured != 0).filter_map(|(line, _)| body(line)).collect();
    let padded = tests.iter().filter(|(i, by)| {
        !by.is_empty() && !elsewhere.contains(*i) && by.iter().all(|id| index.free(id) == Some(true))
    });
    let found = padded.filter_map(|(i, by)| Some((named.get(*i)?, by)));
    found.map(|(f, by)| finding(file, f, by)).collect()
}

/// The finding for `f`, which only the assertion-free tests `by` run.
fn finding(file: &SourceFile, f: &Function, by: &BTreeSet<&str>) -> Finding {
    let some: Vec<String> = by.iter().take(3).map(|id| format!("\"{}\"", split(id).1)).collect();
    let more = if by.len() > 3 { format!(" and {} more", by.len() - 3) } else { String::new() };
    let message = format!("{}() is run only by tests that assert nothing about it: {}{more}", f.name, some.join(", "));
    let line = u32::try_from(f.span.start_line + 1).unwrap_or(u32::MAX);
    Finding::new(CHECK, "padded", Severity::Medium, &file.rel, line, &f.name, &message)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn index(tests: &[(&str, &str, bool)]) -> Index {
        Index { tests: tests.iter().map(|(r, n, f)| (r.to_string(), n.to_string(), *f)).collect() }
    }

    #[test]
    fn ids_answer_as_each_collector_writes_them() {
        let i = index(&[
            ("tests/test_a.py", "test_x", true),
            ("tests/test_a.py", "test_y", false),
            ("test/app.test.js", "parses one", true),
        ]);
        for id in [
            "tests/test_a.py::test_x|run",
            "tests/test_a.py::TestA::test_x[1-2]|run",
            "tests.test_a.test_x",
            "tests.test_a.TestA.test_x",
            "test/app.test.js::parses one",
            "/ci/checkout/test/app.test.js::parses one",
        ] {
            assert_eq!(i.free(id), Some(true), "{id}");
        }
        assert_eq!(i.free("tests/test_a.py::test_y|run"), Some(false));
        // The nearest misses: another file's test of the same name, a name no test has.
        assert_eq!(i.free("tests/test_b.py::test_x|run"), None);
        assert_eq!(i.free("other.test_x"), None);
        assert_eq!(i.free("test/app.test.js::parses two"), None);
    }

    #[test]
    fn a_name_two_tests_share_is_padding_only_if_both_are() {
        let i = index(&[("a.test.js", "works", true), ("a.test.js", "works", false)]);
        assert_eq!(i.free("a.test.js::works"), Some(false));
    }
}
