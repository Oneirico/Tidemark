use std::path::{Path, PathBuf};

use super::*;
use crate::checks::finding::Scope;
use crate::lang::pack_of;

fn run_with(files: &[(&str, &str)], settings: &Map<String, Value>) -> Vec<Finding> {
    let files: Vec<SourceFile> = files
        .iter()
        .map(|(rel, text)| {
            let pack = pack_of(rel).unwrap();
            SourceFile::new(PathBuf::from(rel), (*rel).to_owned(), pack, false, Scope::Runtime, (*text).to_owned())
        })
        .collect();
    let ctx = Ctx::new(Path::new("."), &files);
    CommentNarration
        .run(&ctx, settings)
        .into_iter()
        .filter_map(|o| match o {
            Output::Finding(f) => Some(f),
            _ => None,
        })
        .collect()
}

fn run(files: &[(&str, &str)]) -> Vec<Finding> {
    run_with(files, &Map::new())
}

/// `file:line:rule:measure`, sorted.
fn got(fs: &[Finding]) -> Vec<String> {
    let mut out: Vec<String> =
        fs.iter().map(|f| format!("{}:{}:{}:{}", f.file, f.line, f.rule, f.measure.unwrap_or(0))).collect();
    out.sort();
    out
}

#[test]
fn every_pattern_compiles() {
    for p in [&ANCHOR, &CHANGE, &NARRATION, &TICKET, &DEFENCE, &UPSTREAM, &LICENCE] {
        assert!(p.is_some());
    }
}

#[test]
fn narration_is_found_in_every_packs_comment_syntax() {
    let fs = run(&[
        ("a.py", "# This used to await the plan.\nx = 1\n# No longer retries since #412.\n"),
        ("b.ts", "// It did not recurse.\nconst x = 1;\n/* Moved here on\n * 2026-10-03. */\n"),
        ("c.jl", "# We previously cached it.\nx = 1\n#= Replaced in #88. =#\n"),
        ("d.sh", "x=1\n# Instead of the old loop, one call.\n# Switched to curl in #9.\n"),
        ("e.rs", "/// This used to panic.\nfn f() {}\n// Renamed in #31.\nfn g() {}\n"),
    ]);
    assert_eq!(
        got(&fs),
        ["a.py:1:history:2", "b.ts:1:history:2", "c.jl:1:history:2", "d.sh:2:history:2", "e.rs:1:history:2"]
    );
}

#[test]
fn ticket_and_defence_are_their_own_kinds() {
    let ts = [
        "// #123: the queue drains first.",
        "// Kept per #2766 so the order holds.",
        "// The route is the point of #1027's work.",
        "// Deliberately synchronous.",
        "// Never change this order; it is on purpose.",
    ]
    .join("\n");
    let fs = run(&[("a.ts", &ts)]);
    assert_eq!(got(&fs), ["a.ts:1:ticket:3", "a.ts:4:defence:2"]);
}

#[test]
fn one_instance_of_a_kind_is_not_a_finding_and_allow_raises_the_mark() {
    let one = "# This used to await the plan.\n# Deliberately synchronous.\n# #12: drain first.\n";
    assert!(run(&[("a.py", one)]).is_empty());
    let three = "# It used to sleep.\n# It did not retry.\n# We formerly polled.\n";
    assert_eq!(got(&run(&[("a.py", three)])), ["a.py:1:history:3"]);
    let allow: Map<String, Value> = serde_json::from_str(r#"{"allow": 3}"#).unwrap();
    assert!(run_with(&[("a.py", three)], &allow).is_empty());
}

#[test]
fn a_sentence_wraps_across_line_comments() {
    let rs = "// The listing no longer\n// recurses, as of\n// #4060.\n// It used to.\n";
    assert_eq!(got(&run(&[("a.rs", rs)])), ["a.rs:1:history:2"]);
}

#[test]
fn the_key_names_the_kind_not_the_line() {
    let a = run(&[("a.py", "# It used to sleep.\n# It did not retry.\n")]);
    let b = run(&[("a.py", "x = 1\n\n\n# It used to sleep.\n# It did not retry.\n")]);
    assert_eq!(
        a.iter().map(Finding::baseline_key).collect::<Vec<_>>(),
        b.iter().map(Finding::baseline_key).collect::<Vec<_>>()
    );
    assert_eq!(a.first().map(|f| f.key.as_str()), Some("history"));
}

#[test]
fn the_nearest_false_positives_pass() {
    let py = [
        "# Works around tree-sitter/tree-sitter#1234: the parser drops a trailing newline.",
        "# Fixed upstream in 2026-02-01's release; remove the shim when we require it.",
        "# See https://github.com/x/y/issues/77#issuecomment-1 for the protocol.",
        "# UTC rather than local: the API requires it.",
        "# Times are stored in UTC instead of local time, as the API returns them.",
        "# The previously parsed tree is reused when the text is unchanged.",
        "# A closed handle is no longer usable.",
        "# The cache is used to skip a second parse.",
        "# See #12 for the design.",
        "# The files changed in most commits since the base (#53).",
        "# `--changed` (#52): only the per-file checks run, so a skipped one did not run.",
        "# A run uses every core (#77).",
        "x = '#12: used to be in a string, not a comment, since 2026-01-01'",
        "y = 1  # now in seconds",
    ]
    .join("\n");
    let licence = [
        "/*",
        " * Copyright (c) 2019-2026 The Authors.",
        " * Licensed under the MIT licence. Originally written 2019-03-01;",
        " * modified 2024-05-06 and changed again on 2025-01-01. It used to be GPL.",
        " */",
        "// SPDX-License-Identifier: MIT",
        "export const x = 1;",
    ]
    .join("\n");
    assert!(
        run(&[("a.py", &py), ("b.ts", &licence)]).is_empty(),
        "{:?}",
        got(&run(&[("a.py", &py), ("b.ts", &licence)]))
    );
}

#[test]
fn settings_are_validated() {
    let bad: Map<String, Value> = serde_json::from_str(r#"{"allow": 0}"#).unwrap();
    assert!(CommentNarration.validate(&bad).is_err());
    let unknown: Map<String, Value> = serde_json::from_str(r#"{"alow": 2}"#).unwrap();
    assert!(CommentNarration.validate(&unknown).is_err());
}
