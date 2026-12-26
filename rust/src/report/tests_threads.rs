//! A run on every core says what a run on one says, byte for byte (#77):
//! adopters' baselines are keyed on it. On one thread every check runs whole,
//! as before the run was spread; on more, the checks that may run on chunks.
use std::collections::BTreeMap;
use std::num::NonZeroUsize;
use std::path::Path;

use super::{Mark, View, json, sarif, text};
use crate::engine::config::load_config;
use crate::engine::run::{RunOptions, RunResult, Tree, run_with};

/// Every format of `run`'s report, and its floors.
fn shown(root: &Path, run: &RunResult) -> (String, String, String, String) {
    let root = root.display().to_string();
    let view = View {
        root: &root,
        commit: None,
        version: "test",
        files: run.files,
        findings: &run.findings,
        ran: &run.ran,
        waived: &run.waived,
        shrunk: &[],
        gating: false,
        strict: false,
        mark: Mark::Baseline,
        changed: None,
        hotspots: None,
        hotspots_window: None,
        coupling: None,
        follows: None,
        records: None,
        health: run.health.as_ref(),
        coverage: run.coverage.as_ref(),
        inventory: None,
        report_only: &[],
        renamed: None,
    };
    (json(&view), sarif(&view), text(&view), format!("{:?}", run.floors))
}

fn on(root: &Path, tree: Tree, threads: Option<usize>) -> (String, String, String, String) {
    let options = RunOptions { threads: threads.and_then(NonZeroUsize::new), ..RunOptions::default() };
    let run = run_with(root, load_config(root).unwrap(), tree, &options).unwrap();
    shown(root, &run)
}

fn same_on_one_thread_and_many(root: &Path, tree: Tree) -> usize {
    let one = on(root, tree, Some(1));
    assert!(one.0.contains("\"findings\""), "{}", one.0);
    for threads in [Some(3), None] {
        let many = on(root, tree, threads);
        assert!(one.0 == many.0, "json differs on {threads:?} threads");
        assert!(one.1 == many.1, "sarif differs on {threads:?} threads");
        assert!(one.2 == many.2, "text differs on {threads:?} threads");
        assert_eq!(one.3, many.3, "floors differ on {threads:?} threads");
    }
    one.0.matches("\"rule\"").count()
}

#[test]
fn tidemarks_own_tree_reports_the_same_on_every_core() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    same_on_one_thread_and_many(&repo, Tree::Disk);
}

/// Enough files that every chunked check runs on several chunks and every
/// check that spreads its per-file part does so over several jobs, each file
/// with what most checks find. One variable is read in all of them: `env`
/// reports it once for the run, which a check run on chunks would report per
/// chunk. Tests pin the source text, skip on a variable, and import modules
/// that import each other; every file switches on the same tags.
#[test]
fn findings_across_many_chunks_come_back_once_and_in_order() {
    let mut tree = BTreeMap::new();
    for i in 0..300 {
        let next = (i + 1) % 300;
        let body = format!(
            "import {{ f{next} }} from \"../m{:03}/f{next}\";\n\
             export function f{i}(a, b, c, d, e, f) {{\n  // TODO: finish {i}\n  const k = process.env.SHARED_KEY;\n  \
             if (a && b || c && d || e) {{ return k as any; }}\n  try {{ g(); }} catch (e) {{}}\n  \
             switch (a.kind) {{ case \"copy\": return 1; case \"fork\": return 2; case \"snapshot{}\": return f{next}(); }}\n}}\n{}",
            next % 13,
            i % 3,
            if i % 7 == 0 { "function broken( {\n" } else { "" }
        );
        tree.insert(format!("src/m{:03}/f{i}.ts", i % 13), body.into_bytes());
        let test = format!(
            "import {{ readFileSync }} from \"node:fs\";\nimport {{ f{i} }} from \"../src/m{:03}/f{i}\";\n\
             const src = readFileSync(\"src/m{:03}/f{i}.ts\", \"utf8\");\n\
             test(\"t{i}\", {{ skip: !process.env.LAKE_{} }}, () => {{ assert.match(src, /TODO/); expect(1).toBe(1); }});\n",
            i % 13,
            i % 13,
            i % 5
        );
        tree.insert(format!("test/f{i}.test.ts"), test.into_bytes());
        // Read after every source file, on one thread as on many (#141).
        tree.insert(format!("src/m{:03}/f{i}.css", i % 13), format!("a {{ gap: {}px }}", i + 1).into_bytes());
    }
    let root = Path::new("/tidemark-threads-test-nowhere");
    let rules = same_on_one_thread_and_many(root, Tree::Memory(&tree));
    assert!(rules > 600, "{rules} findings: the tree should plant more than it does");
    let (json, ..) = on(root, Tree::Memory(&tree), None);
    assert_eq!(json.matches("SHARED_KEY is read").count(), 1, "{json}");
    for check in ["source-pins", "tag-dispatch", "cycles", "dark-tests", "style-literals"] {
        assert!(json.contains(&format!("\"check\": \"{check}\"")), "{check} found nothing: {json}");
    }
}
