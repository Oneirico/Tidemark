use std::path::PathBuf;

use super::*;
use crate::checks::finding::Scope;

fn file(rel: &str, text: &str) -> SourceFile {
    let pack = crate::lang::pack_of(rel).unwrap();
    SourceFile::new(PathBuf::from(rel), rel.to_owned(), pack, false, Scope::Runtime, text.to_owned())
}

/// The mutants of line `i` of `text`, as `op: text` trimmed.
fn ops(rel: &str, text: &str, i: usize) -> Vec<String> {
    mutants_of(&file(rel, text), i).into_iter().map(|m| format!("{}: {}", m.op, m.text.trim())).collect()
}

#[test]
fn fragments_unescape_a_pins_regex_and_skip_its_path_and_short_text() {
    assert_eq!(
        fragments(r#"assert.match(src("services/lake.ts"), /await assertAllowed\(req\);/)"#, "services/lake.ts"),
        ["await assertAllowed(req);"]
    );
    assert_eq!(
        fragments(r"assert.match(t, /if \(live\) poll\(\);\s*else stop\(\);/)", "x"),
        ["if (live) poll();", "else stop();"]
    );
    assert_eq!(
        fragments(r#"assert "gate_answer(answer, context)" in (SRC / "server.py").read_text()"#, "server.py"),
        ["gate_answer(answer, context)"]
    );
    assert_eq!(fragments(r#"assert re.search(r"^RETRIES = steps\.MAX - 1$", text)"#, "x"), ["RETRIES = steps.MAX - 1"]);
    // Division is not a regex; a quantified character is not certain; a short run is no evidence.
    assert_eq!(fragments("assert.ok(a / b > c / d)", "x"), Vec::<String>::new());
    assert_eq!(fragments(r"assert.match(s, /colou?r_sch{2}x/)", "x"), Vec::<String>::new());
    assert_eq!(fragments(r#"assert.ok(s.includes("ab"))"#, "x"), Vec::<String>::new());
    // A string that is a code path names a file, not text in it.
    assert_eq!(fragments(r#"read("lib/other.py")"#, "x"), Vec::<String>::new());
}

#[test]
fn plain_runs_end_at_classes_and_escapes_and_keep_escaped_punctuation() {
    assert_eq!(plain_runs(r"return \[cached\][a-z]+ value;"), ["return [cached]", "value;"]);
    assert_eq!(plain_runs(r"handler\.call\(x\)\d{2,}tail_end"), ["handler.call(x)", "tail_end"]);
}

#[test]
fn text_preserving_mutants_come_first_and_nothing_wraps_a_block_head() {
    let js = "async function f(req) {\n    await assertAllowed(req);\n  if (n === 0) {\n  }\n  const x = load(\n    a);\n}\n";
    assert_eq!(ops("a.js", js, 1), ["guard: if (false) await assertAllowed(req);"]);
    assert_eq!(ops("a.js", js, 2), ["flip ===: if (n !== 0) {"]);
    assert_eq!(ops("a.js", js, 4), Vec::<String>::new());
    let py = "def f(answer, ctx):\n    answer = gate(answer, ctx)\n    return answer\n";
    assert_eq!(ops("a.py", py, 1), ["guard: if False: answer = gate(answer, ctx)", "discard: gate(answer, ctx)"]);
    let jl = "function f(x)\n  x = f(x) + 1\nend\n";
    assert_eq!(ops("a.jl", jl, 1), ["guard: false && (x = f(x) + 1)", "discard: f(x) + 1"]);
}

#[test]
fn the_inside_of_a_string_is_flipped_never_wrapped() {
    let py = "Q = \"\"\"\n        SELECT * FROM t\n        ORDER BY at DESC\n\"\"\"\n";
    assert_eq!(ops("a.py", py, 2), ["flip DESC: ORDER BY at ASC"]);
    let js = "const q = `\n  doThing(x);\n`;\n";
    assert_eq!(ops("a.js", js, 1), Vec::<String>::new());
}

#[test]
fn a_discard_needs_the_value_to_read_the_name_and_an_argument_line_is_no_statement() {
    // `x = load()` dropped would leave `x` unset: the next line fails for that, not for the bug.
    assert_eq!(ops("a.js", "function f() {\n  x = load(y);\n}\n", 1), ["guard: if (false) x = load(y);"]);
    assert_eq!(
        ops("a.js", "function f() {\n  this.x = g(this.x);\n}\n", 1).get(1).unwrap(),
        "discard: void (g(this.x));"
    );
    // `a.x` is not `x`.
    assert_eq!(ops("a.py", "def f():\n    x = g(a.x)\n", 1), ["guard: if False: x = g(a.x)"]);
    assert_eq!(ops("a.jl", "foo(a,\n    bar(b))\n", 1), Vec::<String>::new());
}

#[test]
fn a_trailing_comment_stays_outside_the_wrapping_and_is_not_flipped() {
    assert_eq!(ops("a.jl", "function f(x)\n  check(x) # true\nend\n", 1), ["guard: false && (check(x)) # true"]);
    assert_eq!(ops("a.js", "function f() {\n  ok(a || b); // x && y\n}\n", 1)[1], "flip ||: ok(a && b); // x && y");
}

#[test]
fn a_language_without_the_capability_is_only_flipped() {
    assert_eq!(ops("a.sh", "run_it --fast\n[ \"$a\" == b ] && go\n", 1), ["flip ==: [ \"$a\" != b ] && go"]);
    assert_eq!(ops("a.sh", "run_it --fast\n", 0), Vec::<String>::new());
    assert_eq!(ops("a.rs", "fn f() {\n    let ok = true;\n}\n", 1), ["flip true: let ok = false;"]);
}

#[test]
fn flips_take_whole_words_only() {
    assert_eq!(flip("  trueish = untrue").map(|o| o.text), None);
    assert_eq!(flip("  x = true").map(|o| o.op), Some("flip true".to_owned()));
}

#[test]
fn pinned_lines_are_those_holding_the_longest_fragment_found_at_all() {
    let lines: Vec<String> =
        ["a();", "  await assertAllowed(req);", "b();", "await assertAllowed(req);"].map(str::to_owned).to_vec();
    assert_eq!(pinned_lines(&lines, r"assert.match(s, /await assertAllowed\(req\);/)", "x"), [1, 3]);
    assert_eq!(pinned_lines(&lines, r"assert.match(s, /nowhere in the file/)", "x"), Vec::<usize>::new());
}
