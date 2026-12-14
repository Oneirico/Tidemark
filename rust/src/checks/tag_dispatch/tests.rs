//! The planted dispatch, and beside it what looks like it and is not; the
//! cases are test/tag-dispatch.test.mjs's, per language.
use std::path::{Path, PathBuf};

use serde_json::json;

use super::*;
use crate::checks::context::SourceFile;
use crate::checks::finding::Scope;
use crate::lang::{compile, pack_of, packs};

const CHAIN: [&str; 3] = ["copy", "fork", "snapshot"];

fn run_with(files: &[(String, String)], settings: serde_json::Value) -> Vec<Finding> {
    let files: Vec<SourceFile> = files
        .iter()
        .map(|(rel, text)| {
            let pack = pack_of(rel).unwrap();
            let is_test = rel.starts_with("test/");
            SourceFile::new(PathBuf::from(rel), rel.clone(), pack, is_test, Scope::Runtime, text.clone())
        })
        .collect();
    let ctx = Ctx::new(Path::new("."), &files);
    let map = settings.as_object().unwrap().clone();
    TagDispatch.validate(&map).unwrap();
    TagDispatch
        .run(&ctx, &map)
        .into_iter()
        .filter_map(|o| match o {
            Output::Finding(f) => Some(f),
            _ => None,
        })
        .collect()
}

pub(super) fn run(files: &[(String, String)]) -> Vec<Finding> {
    run_with(files, json!({}))
}

pub(super) fn keys(fs: &[Finding]) -> Vec<String> {
    let mut out: Vec<String> =
        fs.iter().map(|f| format!("{}:{}:{}={}", f.file, f.severity.as_str(), f.key, f.measure.unwrap())).collect();
    out.sort();
    out
}

pub(super) fn file(rel: &str, text: &str) -> (String, String) {
    (rel.to_owned(), text.to_owned())
}

/// `n` files, each with one function branching on `subject` over `values`.
fn spread(n: usize, subject: &str, values: &[&str], prefix: &str) -> Vec<(String, String)> {
    (0..n)
        .map(|i| {
            let arms: String = values.iter().map(|v| format!("  if ({subject} === \"{v}\") return {i};\n")).collect();
            (format!("src/{prefix}{i}.ts"), format!("export function f{i}(x) {{\n{arms}  return -1;\n}}\n"))
        })
        .collect()
}

#[test]
fn every_query_compiles_on_every_grammar_of_its_pack() {
    for pack in packs() {
        let Some(d) = pack.caps.dispatch else { continue };
        for ext in pack.extensions {
            let path = format!("a{ext}");
            for q in [Some(d.branches), d.tables, Some(d.lookups)].into_iter().flatten() {
                assert_eq!(compile(pack, &path, q), Ok(()));
            }
        }
    }
}

#[test]
fn one_vocabulary_in_six_files_is_medium_one_finding_per_file() {
    let mut files = spread(6, "x.kind", &CHAIN, "m");
    files.push(file("src/guard.ts", "export const g = (x) => { if (x.kind === \"copy\") return 1; return 0; };\n"));
    // Spread as widely, and still not dispatch: narrowing, environment names
    // (config-in-code's), and two-armed flags.
    for i in 0..4 {
        files.push(file(
            &format!("src/narrow{i}.ts"),
            &format!(
                "export const n{i} = (value) => (typeof value === \"string\" ? 1 : typeof value === \"number\" ? 2 : typeof value === \"boolean\" ? 3 : 0);\n\
                 export const e{i} = () => (process.env.mode === \"a\" ? 1 : process.env.mode === \"b\" ? 2 : process.env.mode === \"c\" ? 3 : 0);\n\
                 export const t{i} = (r) => (r.status === \"on\" ? 1 : r.status === \"off\" ? 2 : 0);\n"
            ),
        ));
    }
    files.push(file(
        "test/a.test.ts",
        "test(\"t\", () => { if (x.kind === \"copy\") a(); else if (x.kind === \"fork\") b(); else if (x.kind === \"snapshot\") c(); });\n",
    ));
    let fs = run(&files);
    let want: Vec<String> = (0..6).map(|i| format!("src/m{i}.ts:medium:copy|fork|snapshot=1")).collect();
    assert_eq!(keys(&fs), want);
    assert!(
        fs[0].message.contains("{copy, fork, snapshot} is dispatched on in 6 places across 6 files (1 here; by kind)"),
        "{}",
        fs[0].message
    );
    assert_eq!((fs[0].check.as_str(), fs[0].rule.as_str(), fs[0].line), ("tag-dispatch", "branch", 2));
}

#[test]
fn a_vocabulary_is_its_tags_not_its_subjects_name() {
    let mut files = spread(1, "x.kind", &CHAIN, "a");
    files.extend(spread(1, "start", &CHAIN, "b"));
    files.extend(spread(1, "kind", &["copy", "fork", "pin_fork"], "c"));
    files.extend(spread(3, "node.kind", &["Identifier", "Literal", "Call"], "ast"));
    // One word in common ("copy") does not make a git verb a chain start.
    files.extend(spread(3, "verb", &["copy", "merge", "rebase"], "git"));
    let fs = run(&files);
    let found: BTreeSet<&str> = fs.iter().map(|f| f.key.as_str()).collect();
    // Each file is keyed by its own tags (#15), so `c` has a key of its own;
    // its message says it is the chain's vocabulary, and the git verbs' is not.
    let want = ["Call|Identifier|Literal", "copy|fork|pin_fork", "copy|fork|snapshot", "copy|merge|rebase"];
    assert_eq!(found, BTreeSet::from(want));
    for key in ["copy|fork|snapshot", "copy|fork|pin_fork"] {
        let chain = fs.iter().find(|f| f.key == key).unwrap();
        assert!(chain.message.contains("by kind, start"), "{}", chain.message);
    }
    let git = fs.iter().find(|f| f.key == "copy|merge|rebase").unwrap();
    assert!(!git.message.contains("fork"), "{}", git.message);
}

#[test]
fn a_two_armed_ladder_counts_only_inside_a_vocabulary_others_establish() {
    let two = |i: usize| {
        file(
            &format!("src/two{i}.ts"),
            &format!("export const g{i} = (f) => (f.lang === \"js\" ? 1 : f.lang === \"py\" ? 2 : 3);\n"),
        )
    };
    let alone: Vec<_> = (0..4).map(two).collect();
    assert!(run(&alone).is_empty(), "two arms alone are a flag, not a vocabulary");
    let mut files: Vec<_> = (0..2).map(two).collect();
    files.extend(spread(1, "file.lang", &["js", "py", "jl"], "three"));
    assert_eq!(
        keys(&run(&files)),
        // Each keyed by the tags it compares itself (#15).
        ["src/three0.ts:low:jl|js|py=1", "src/two0.ts:low:js|py=1", "src/two1.ts:low:js|py=1"]
    );
}

fn table(name: &str) -> String {
    format!("export const {name} = {{ copy: \"Copy\", fork: \"Fork\", snapshot: \"Snapshot\" }};\n")
}

#[test]
fn tables_in_several_files_are_sites_and_two_in_one_file_are_one() {
    let mut files = spread(1, "x.kind", &CHAIN, "m");
    files.push(file("src/labels.ts", &(table("LABEL") + &table("TITLE"))));
    files.push(file("src/icons.ts", &table("ICON")));
    let fs = run(&files);
    assert_eq!(
        keys(&fs),
        [
            "src/icons.ts:low:copy|fork|snapshot=1",
            "src/labels.ts:low:copy|fork|snapshot=1",
            "src/m0.ts:low:copy|fork|snapshot=1"
        ]
    );
    assert!(fs[0].message.contains("2 of them per-member tables"), "{}", fs[0].message);
}

#[test]
fn one_table_is_the_registry_and_is_credited() {
    let mut files = spread(3, "x.kind", &CHAIN, "m");
    files.push(file("src/registry.ts", &table("HANDLERS")));
    let fs = run(&files);
    assert_eq!(
        keys(&fs),
        [
            "src/m0.ts:low:copy|fork|snapshot=1",
            "src/m1.ts:low:copy|fork|snapshot=1",
            "src/m2.ts:low:copy|fork|snapshot=1"
        ]
    );
    assert!(fs[0].message.contains("the table at src/registry.ts:1 already holds it"), "{}", fs[0].message);
}

#[test]
fn a_table_of_methods_is_a_table() {
    // Not in the JavaScript, which read only `key: value`: `{ copy() {…} }`
    // maps each member to a handler exactly as `copy: () => …` does.
    let mut files = spread(3, "x.kind", &CHAIN, "m");
    files.push(file("src/registry.ts", "export const H = { copy() { return 1; }, fork() {}, snapshot() {} };\n"));
    let fs = run(&files);
    assert!(fs[0].message.contains("the table at src/registry.ts:1"), "{}", fs[0].message);
}

#[test]
fn a_record_is_not_a_table() {
    let mut files = spread(1, "x.kind", &CHAIN, "m");
    files.push(file("src/r1.ts", "export const r = (a) => ({ copy: a.copy, fork: make(a), snapshot: a.snap });\n"));
    files.push(file("src/r2.ts", "export const s = (b) => ({ copy: b.copy, fork: other(b), snapshot: b.snap });\n"));
    assert!(run(&files).is_empty(), "values of every kind are a record's fields, not what each member maps to");
}

/// #111's reproduction: one real switch on "id", "name" and "label".
fn purpose_switch() -> (String, String) {
    file(
        "src/seed.ts",
        "export function f(c) { switch (c.purpose) { case \"id\": return 1; case \"name\": return 2; case \"label\": return 3; } }\n",
    )
}

#[test]
fn records_with_the_switched_on_names_as_fields_are_not_tables() {
    let mut files = vec![purpose_switch()];
    for i in 1..=12 {
        files.push(file(
            &format!("src/f{i}.ts"),
            &format!("export const row{i} = {{ id: \"r{i}\", name: \"Row\", label: \"Row\" }};\n"),
        ));
    }
    // Prisma's selects, a column spec, a row: each has a field no branch
    // compares, or gives two of them one value.
    files.push(file(
        "src/q.ts",
        "export const q = () => db.user.findMany({ select: { id: true, name: true, label: true } });\n",
    ));
    files.push(file(
        "src/p.ts",
        "export const p = () => db.user.findMany({ select: { id: true, name: true, slug: true } });\n",
    ));
    files.push(file("src/c.ts", "export const C = [{ id: \"a\", name: \"A\", label: \"Alpha\", width: \"90px\" }];\n"));
    files.push(file("pkg/r.py", "ROW = {\"id\": \"r1\", \"name\": \"Row\", \"label\": \"Row\"}\n"));
    assert!(run(&files).is_empty(), "{:?}", keys(&run(&files)));
    // The switch spread across files is still dispatch, and the records
    // beside it are still not tables.
    let mut spread_ = spread(6, "c.purpose", &["id", "name", "label"], "s");
    spread_.extend(files);
    let fs = run(&spread_);
    let mut want: Vec<String> = (0..6).map(|i| format!("src/s{i}.ts:medium:id|label|name=1")).collect();
    want.push("src/seed.ts:medium:id|label|name=1".to_owned());
    assert_eq!(keys(&fs), want);
    assert!(!fs[0].message.contains("tables"), "{}", fs[0].message);
}

#[test]
fn records_do_not_chain_into_one_vocabulary() {
    // Each record shares half its fields with the next, and the first and
    // last each touch a different switch: records joined each other once,
    // and bridged the two switches into one vocabulary.
    let mut files = spread(3, "x.kind", &CHAIN, "m");
    files.extend(spread(3, "op", &["eq", "gt", "lt"], "op"));
    files.push(file("src/r1.ts", "export const A = { copy: 1, fork: 2, snapshot: 3, eq: 4, gt: 5 };\n"));
    files.push(file("src/r2.ts", "export const B = { fork: 1, snapshot: 2, eq: 3, gt: 4, lt: 5 };\n"));
    let found: BTreeSet<String> = run(&files).into_iter().map(|f| f.key).collect();
    assert_eq!(found, BTreeSet::from(["copy|fork|snapshot".to_owned(), "eq|gt|lt".to_owned()]));
}

#[test]
fn a_wide_table_does_not_bridge_two_vocabularies() {
    let keys_: Vec<String> = ["copy", "fork", "snapshot", "eq", "gt", "lt", "a", "b", "c", "d", "e", "f"]
        .iter()
        .map(|k| format!("{k}: \"{k}\""))
        .collect();
    let mut files = spread(3, "x.kind", &CHAIN, "m");
    files.extend(spread(3, "op", &["eq", "gt", "lt"], "op"));
    files.push(file("src/entity.ts", &format!("export const ENTITY = {{ {} }};\n", keys_.join(", "))));
    let found: BTreeSet<String> = run(&files).into_iter().map(|f| f.key).collect();
    assert_eq!(found, BTreeSet::from(["copy|fork|snapshot".to_owned(), "eq|gt|lt".to_owned()]));
}

#[test]
fn a_vocabulary_nobody_branches_on_is_data() {
    let files = vec![file("src/t1.ts", &table("A")), file("src/t2.ts", &table("B")), file("src/t3.ts", &table("C"))];
    assert!(run(&files).is_empty(), "a family of records — data, not dispatch");
}

#[test]
fn switch_includes_python_match_elif_in_and_julia_symbols_are_branch_sites() {
    let files = vec![
        file(
            "src/a.ts",
            "export function a(v) {\n  switch (v.lang) {\n    case \"js\": return 1;\n    case \"py\": return 2;\n    case \"jl\": return 3;\n  }\n}\n",
        ),
        file("src/b.ts", "export const b = (v) => [\"js\", \"py\", \"jl\"].includes(v.lang);\n"),
        file(
            "pkg/c.py",
            "def c(f):\n    if f.lang == \"js\":\n        return 1\n    elif f.lang == \"py\":\n        return 2\n    elif f.lang == \"jl\":\n        return 3\n",
        ),
        file(
            "pkg/d.py",
            "def d(f):\n    match f.lang:\n        case \"js\":\n            return 1\n        case \"py\":\n            return 2\n        case \"jl\":\n            return 3\n",
        ),
        file("pkg/e.py", "def e(f):\n    return f.lang in (\"js\", \"py\", \"jl\")\n"),
        file("src/F.jl", "function g(f)\n  f.lang === :js ? 1 : f.lang === :py ? 2 : f.lang === :jl ? 3 : 0\nend\n"),
    ];
    let want: Vec<String> = ["pkg/c.py", "pkg/d.py", "pkg/e.py", "src/F.jl", "src/a.ts", "src/b.ts"]
        .iter()
        .map(|f| format!("{f}:medium:jl|js|py=1"))
        .collect();
    assert_eq!(keys(&run(&files)), want);
}

#[test]
fn the_tree_reads_what_the_lines_missed() {
    // Not in the JavaScript, whose patterns took the first literal of a case
    // and only `x == :a` in Julia: `case "js" | "py":` is two cases, a tag may
    // come first in Julia, and a Julia `Dict` keyed by symbols is a table.
    let mut files = spread(1, "file.lang", &["js", "py", "jl"], "three");
    files.extend([
        file("pkg/a.py", "def a(f):\n    match f.lang:\n        case \"js\" | \"py\":\n            return 1\n        case \"jl\":\n            return 3\n"),
        file("src/B.jl", "g(f) = :js == f.lang ? 1 : :py == f.lang ? 2 : :jl == f.lang ? 3 : 0\n"),
        file("src/C.jl", "const NAMES = Dict(:js => \"JavaScript\", :py => \"Python\", :jl => \"Julia\")\n"),
    ]);
    let fs = run(&files);
    assert_eq!(keys(&fs), ["pkg/a.py:low:jl|js|py=1", "src/B.jl:low:jl|js|py=1", "src/three0.ts:low:jl|js|py=1"]);
    assert!(fs[0].message.contains("the table at src/C.jl:1"), "{}", fs[0].message);
}

#[test]
fn python_reads_is_not_in_dict_tables_and_get_lookups() {
    let files = vec![
        file("pkg/a.py", "def a(f):\n    return f.lang is \"js\" or f.lang is not \"py\" or f.lang == \"jl\"\n"),
        file("pkg/b.py", "def b(f):\n    return f.lang not in [\"js\", \"py\", \"jl\"]\n"),
        file("pkg/c.py", "def c(f):\n    return 'js' == f.lang or 'py' != f.lang or f.lang == Lang.JL\n"),
        file(
            "pkg/d.py",
            "NAMES = {\"js\": \"JavaScript\", \"py\": \"Python\", \"jl\": \"Julia\"}\ndef d(f):\n    return NAMES.get(f.lang, \"?\")\n",
        ),
    ];
    let fs = run(&files);
    // `c` compares with `Lang.JL`, not "jl": its two shared tags still join it.
    assert_eq!(keys(&fs), ["pkg/a.py:low:jl|js|py=1", "pkg/b.py:low:jl|js|py=1", "pkg/c.py:low:Lang.JL|js|py=1"]);
    assert!(fs[0].message.contains("the table at pkg/d.py:1 already holds it"), "{}", fs[0].message);
}

#[test]
fn the_nearest_false_positives_per_language_are_not_sites() {
    let files = vec![
        // Narrowing, the environment, constants, one-letter locals, strings
        // that only look like comparisons, and a comparison of two names.
        file(
            "pkg/a.py",
            "def a(v, k):\n    if type(v) == \"str\" or isinstance(v, str):\n        return 1\n    if os.environ.mode == \"a\" or os.environ.mode == \"b\" or os.environ.mode == \"c\":\n        return 2\n    s = 'x.kind == \"a\"; x.kind == \"b\"; x.kind == \"c\"'\n    return k == \"a\" or k == \"b\" or k == \"c\" or v.kind == w.kind\n",
        ),
        file(
            "pkg/b.py",
            "MODE = 1\ndef b(v):\n    return MODE == \"a\" or MODE == \"b\" or MODE == \"c\" or v.kind == f\"{a}\" or v.kind == f\"{b}\" or v.kind == f\"{c}\"\n",
        ),
        file(
            "src/C.jl",
            "h(x) = typeof(x) == \"a\" || ENV.mode == \"a\" || ENV.mode == \"b\" || ENV.mode == \"c\" || x.kind == \"a b\"\n",
        ),
        file(
            "src/d.ts",
            "// x.kind === \"a\"; x.kind === \"b\"; x.kind === \"c\"\nexport const d = (e) => e.key === \"Enter\" || e.key === \"Escape\" || e.key === \"Tab\" || `${e.kind}` === `a${1}`;\n",
        ),
    ];
    let mut all = files.clone();
    all.extend(files.iter().map(|(rel, text)| (rel.replace("pkg/", "pkg/z").replace("src/", "src/z"), text.clone())));
    assert!(run(&all).is_empty(), "{:?}", keys(&run(&all)));
}

#[test]
fn a_lookup_by_the_subject_is_named_as_the_cure() {
    let mut files = spread(3, "x.kind", &CHAIN, "m");
    files.push(file("src/use.ts", "export const h = (x) => HANDLERS[x.kind](x) ?? LABELS.get(x.kind);\n"));
    let fs = run(&files);
    assert!(fs[0].message.contains("2 lookup(s) by kind already dispatch through a table"), "{}", fs[0].message);
}

fn three_editors() -> Vec<(String, String)> {
    spread(3, "e.type", &["preview", "save", "reset"], "m")
}

#[test]
fn grades_are_a_setting() {
    let fs = run_with(&three_editors(), json!({ "grades": { "high": { "sites": 3, "files": 3 } } }));
    assert_eq!(fs.len(), 3);
    assert!(fs.iter().all(|f| f.severity == Severity::High));
}

#[test]
fn a_sanctioned_vocabulary_is_allowed_with_its_reason() {
    let because = "each editor owns one exhaustive onEvent switch (component contract)";
    let allow = json!({ "allow": [{ "tags": ["preview", "save"], "because": because }] });
    assert!(run_with(&three_editors(), allow).is_empty());
    assert_eq!(run(&three_editors()).len(), 3);
}

#[test]
fn a_name_can_be_ignored() {
    assert!(run_with(&three_editors(), json!({ "ignore": ["type"] })).is_empty());
}

#[test]
fn arms_is_a_setting() {
    let two = spread(3, "x.mode", &["a", "b"], "m");
    assert!(run(&two).is_empty());
    assert_eq!(run_with(&two, json!({ "arms": 2 })).len(), 3);
}

#[test]
fn settings_are_refused_by_name_and_shape() {
    let check = |v: serde_json::Value| TagDispatch.validate(v.as_object().unwrap());
    assert_eq!(check(json!({})), Ok(()));
    assert!(check(json!({ "budget": 5 })).unwrap_err().contains("budget"));
    assert!(check(json!({ "grades": { "severe": { "sites": 1 } } })).unwrap_err().contains("severe"));
    assert!(check(json!({ "grades": { "low": { "site": 1 } } })).unwrap_err().contains("site"));
    assert!(check(json!({ "arms": "3" })).is_err());
    assert!(check(json!({ "arms": 1 })).unwrap_err().contains("arms"));
    // An allow entry without its reason, or with no tags (which would allow
    // every vocabulary), is refused rather than read.
    assert!(check(json!({ "allow": [{ "tags": ["a"] }] })).unwrap_err().contains("because"));
    assert!(check(json!({ "allow": [{ "tags": [], "because": "x" }] })).unwrap_err().contains("tags"));
}

#[test]
fn a_file_keeps_its_key_when_other_files_change_the_vocabulary() {
    // The pilot's case (#15): more files comparing `CLAIMED` made it one of
    // the vocabulary's three most common tags, and renamed the finding in
    // every file that never mentions it.
    let before = spread(3, "job.state", &["DONE", "ERROR", "QUEUED"], "a");
    let mut after = before.clone();
    after.extend(spread(4, "job.state", &["CLAIMED", "DONE", "ERROR"], "b"));
    let key = |fs: &[Finding], file: &str| fs.iter().find(|f| f.file == file).map(|f| f.key.clone());
    let (was, now) = (run(&before), run(&after));
    assert_eq!(key(&was, "src/a0.ts").as_deref(), Some("DONE|ERROR|QUEUED"));
    assert_eq!(key(&now, "src/a0.ts"), key(&was, "src/a0.ts"));
    assert_eq!(key(&now, "src/b0.ts").as_deref(), Some("CLAIMED|DONE|ERROR"));
    // The message still names the vocabulary's most common tags.
    let message = now.iter().find(|f| f.file == "src/a0.ts").map(|f| f.message.clone()).unwrap_or_default();
    assert!(message.starts_with("{DONE, ERROR, CLAIMED, QUEUED}"), "{message}");
    // The nearest miss: a tag the file itself adds, sorting first, renames
    // that file's finding and no other.
    let mut own = before.clone();
    own[0] = spread(1, "job.state", &["CANCELLED", "DONE", "ERROR", "QUEUED"], "a").remove(0);
    let renamed = run(&own);
    assert_eq!(key(&renamed, "src/a0.ts").as_deref(), Some("CANCELLED|DONE|ERROR"));
    assert_eq!(key(&renamed, "src/a1.ts"), key(&was, "src/a1.ts"));
}
