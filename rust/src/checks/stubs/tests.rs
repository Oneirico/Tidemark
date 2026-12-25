use std::path::{Path, PathBuf};

use super::*;
use crate::checks::finding::Scope;
use crate::lang::pack_of;

fn run(files: &[(&str, &str)]) -> Vec<Finding> {
    let files: Vec<SourceFile> = files
        .iter()
        .map(|(rel, text)| {
            let pack = pack_of(rel).unwrap();
            let is_test = rel.starts_with("test/");
            SourceFile::new(PathBuf::from(rel), (*rel).to_owned(), pack, is_test, Scope::Runtime, (*text).to_owned())
        })
        .collect();
    let ctx = Ctx::new(Path::new("."), &files);
    Stubs
        .run(&ctx, &Map::new())
        .into_iter()
        .filter_map(|o| match o {
            Output::Finding(f) => Some(f),
            _ => None,
        })
        .collect()
}

/// `file:line:rule:severity`, sorted.
fn got(fs: &[Finding]) -> Vec<String> {
    let mut out: Vec<String> =
        fs.iter().map(|f| format!("{}:{}:{}:{}", f.file, f.line, f.rule, f.severity.as_str())).collect();
    out.sort();
    out
}

#[test]
fn markers_not_implemented_and_empty_bodies_in_runtime_code_but_not_abstract_methods_or_tests() {
    let py = [
        "# TODO: check the auth token here",
        "x = 1  # FIXME later",
        "s = 'a TODO in a string'",
        "def todo():",
        "    raise NotImplementedError",
        "",
        "class Base:",
        "    @abstractmethod",
        "    def run(self):",
        "        raise NotImplementedError",
        "",
        "def empty():",
        "    pass",
        "def proto(self) -> int: ...",
        "# prose that mentions a TODO is not one",
    ]
    .join("\n");
    let fs = run(&[
        ("src/a.py", &py),
        ("src/b.ts", "export function f() {\n  throw new Error(\"not implemented\");\n}\n"),
        ("test/a.test.ts", "// TODO: more cases\n"),
    ]);
    assert_eq!(
        got(&fs),
        [
            "src/a.py:12:empty-body:low",
            "src/a.py:1:marker:medium",
            "src/a.py:2:marker:low",
            "src/a.py:5:not-implemented:medium",
            "src/b.ts:2:not-implemented:medium",
        ]
    );
    let keys: Vec<&str> = fs.iter().map(|f| f.key.as_str()).collect();
    assert!(keys.contains(&"TODO|check the auth token here"), "{keys:?}");
    assert!(keys.contains(&"FIXME|later"), "{keys:?}");
    assert!(keys.contains(&"raise NotImplementedError"), "{keys:?}");
    assert!(keys.contains(&"empty"), "{keys:?}");
    let todo = fs.iter().find(|f| f.rule == "marker" && f.line == 1).unwrap();
    assert_eq!(todo.message, "TODO on a security-relevant line: check the auth token here");
}

#[test]
fn a_marker_opens_any_kind_of_comment_line_in_every_language() {
    let js = "/*\n * HACK(perf): skip the cache\n */\nconst a = 1; // XXX: brittle */\n";
    let jl = "#= TODO: split this =#\nx = 1\n";
    let sh = "#!/bin/sh\n# FIXME validate the input\necho hi\n";
    let fs = run(&[("a.js", js), ("a.jl", jl), ("a.sh", sh)]);
    assert_eq!(got(&fs), ["a.jl:1:marker:low", "a.js:2:marker:low", "a.js:4:marker:low", "a.sh:2:marker:medium"]);
    let keys: Vec<&str> = fs.iter().map(|f| f.key.as_str()).collect();
    assert!(keys.contains(&"HACK|perf): skip the cache") && keys.contains(&"TODO|split this"), "{keys:?}");
}

#[test]
fn a_marker_word_inside_another_word_or_in_code_is_not_one() {
    let js = "// TODOS are tracked elsewhere\n// see the XXXL size\nconst TODO = 'FIXME: not a comment';\n";
    assert!(run(&[("a.js", js)]).is_empty());
}

#[test]
fn the_key_names_what_never_where() {
    let a = run(&[("a.py", "# TODO: later\n")]);
    let b = run(&[("a.py", "\n\nx = 1\n# TODO: later\n")]);
    assert_eq!((a[0].key.as_str(), a[0].line), ("TODO|later", 1));
    assert_eq!((b[0].key.as_str(), b[0].line), ("TODO|later", 4));
}

#[test]
fn not_implemented_per_language() {
    let js = "function a() { throw new Error('TODO: wire it'); }\nfunction b() { throw Error(`Unimplemented`); }\n";
    let jl = "function f(x)\n    error(\"not implemented\")\nend\n";
    let py = "def f():\n    raise NotImplementedError('soon')\n";
    let fs = run(&[("a.js", js), ("a.jl", jl), ("a.py", py)]);
    assert_eq!(
        got(&fs),
        [
            "a.jl:2:not-implemented:medium",
            "a.js:1:not-implemented:medium",
            "a.js:2:not-implemented:medium",
            "a.py:2:not-implemented:medium",
        ]
    );
}

#[test]
fn an_error_that_is_not_a_stub_is_not_one() {
    let js = "function a() { throw new Error('not found'); }\nfunction b() { throw new TypeError('todo'); }\nconst m = 'not implemented';\n";
    let jl = "function f(x)\n    error(\"implemented badly: $x\")\nend\n";
    let py = "def f():\n    raise ValueError('not implemented')\n\ndef g():\n    return NotImplemented\n";
    assert!(run(&[("a.js", js), ("a.jl", jl), ("a.py", py)]).is_empty());
}

#[test]
fn an_abstract_method_is_a_contract_by_its_own_decorators_only() {
    let py = [
        "class A:",
        "    @abc.abstractmethod",
        "    def run(self):",
        "        raise NotImplementedError",
        "    @property",
        "    def name(self):",
        "        raise NotImplementedError",
        "",
    ]
    .join("\n");
    assert_eq!(got(&run(&[("a.py", &py)])), ["a.py:7:not-implemented:medium"]);
}

#[test]
fn empty_bodies_are_pass_or_an_empty_return_but_not_ellipsis_dunders_or_explained_ones() {
    let py = [
        "def a():",
        "    return None",
        "def b(): return []",
        "def c():",
        "    ...",
        "def __init__(self):",
        "    pass",
        "def d():",
        "    \"\"\"Nothing to do: the default is right.\"\"\"",
        "    pass",
        "def e():",
        "    # the base class does the work",
        "    pass",
        "def f():",
        "    return 1",
        "",
    ]
    .join("\n");
    let fs = run(&[("a.py", &py)]);
    assert_eq!(got(&fs), ["a.py:1:empty-body:low", "a.py:3:empty-body:low"]);
    assert_eq!(fs[0].message, "a() does nothing (`return None`) — finish it, or say why it is empty");
}

#[test]
fn an_empty_javascript_function_is_a_callback_not_a_stub() {
    assert!(run(&[("a.js", "const noop = () => {};\nfunction f() {}\n")]).is_empty());
}

#[test]
fn placeholder_text_in_a_string_or_markup_but_not_in_a_comment() {
    let tsx = "const a = 'Lorem  ipsum dolor';\nconst b = <p>lorem ipsum</p>;\n// lorem ipsum in a comment\nconst loremipsum = 1;\n";
    let py = "\"\"\"Lorem ipsum, the module's docstring.\"\"\"\ns = \"lorem ipsum\"\n";
    let fs = run(&[("a.tsx", tsx), ("a.py", py)]);
    assert_eq!(got(&fs), ["a.py:2:placeholder:low", "a.tsx:1:placeholder:low", "a.tsx:2:placeholder:low"]);
    assert!(fs.iter().all(|f| f.key == "lorem-ipsum"));
}

#[test]
fn placeholder_text_wrapped_over_lines_but_not_a_list_of_words() {
    let wrapped = "const a = `\n  Lorem\n  ipsum dolor\n  sit`;\nconst b = <p>x lorem\n  ipsum</p>;\n";
    assert_eq!(got(&run(&[("a.tsx", wrapped)])), ["a.tsx:2:placeholder:low", "a.tsx:5:placeholder:low"]);
    let words = "const a = `\nlorem\nipsum\ndolor`;\nconst b = ['lorem',\n  'ipsum'];\nconst c = `lorem\n\nipsum x`;\n";
    assert!(run(&[("a.ts", words)]).is_empty());
}

#[test]
fn settings_are_refused() {
    let mut s = Map::new();
    assert_eq!(Stubs.validate(&s), Ok(()));
    s.insert("markers".into(), serde_json::json!(["TODO"]));
    assert_eq!(Stubs.validate(&s), Err("markers: unknown setting".to_owned()));
}
