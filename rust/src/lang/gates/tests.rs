use std::time::Duration;

use super::*;
use crate::lang::{BASH, JAVASCRIPT, JULIA, PYTHON, Pack, compile, pack_of, parse};

/// Every query of a pack's `gates`, by name.
fn queries(gates: &Gates) -> Vec<(&'static str, &'static str)> {
    let mut out = vec![("assignments", gates.assignments)];
    out.extend(gates.skips.map(|s| ("sites", s.sites)));
    out.extend(gates.reads.map(|r| ("loops", r.loops)));
    out.extend(gates.imports.map(|i| ("imports", i.query)));
    out
}

#[test]
fn every_query_compiles_on_every_grammar_of_its_pack() {
    let grammars: [(&Pack, &[&str]); 3] =
        [(&JAVASCRIPT, &["a.js", "a.ts", "a.tsx"]), (&PYTHON, &["a.py"]), (&JULIA, &["a.jl"])];
    for (pack, paths) in grammars {
        let gates = pack.caps.gates.unwrap();
        for (name, query) in queries(gates) {
            for path in paths {
                assert_eq!(compile(pack, path, query), Ok(()), "{} {name}", pack.id);
            }
        }
    }
}

#[test]
fn shell_has_no_gates() {
    assert!(BASH.caps.gates.is_none());
}

/// What the expression statement `expr` reads as, in the file at `path`.
fn value_of(path: &str, expr: &str) -> String {
    let pack = pack_of(path).unwrap();
    let parsed = parse(pack, path, expr, Duration::from_secs(5));
    assert!(parsed.issues.is_empty(), "{path}: {expr}");
    let tree = parsed.tree.unwrap();
    let gates = pack.caps.gates.unwrap();
    // The outermost node that is not a statement: the expression itself.
    let node = descendants(tree.root_node())
        .into_iter()
        .find(|n| !n.kind().contains("statement") && !matches!(n.kind(), "program" | "module" | "source_file"))
        .unwrap();
    match (gates.value)(node, expr) {
        Value::Env(v) => format!("env {v}"),
        Value::Unset(v) => format!("unset {v}"),
        Value::Name(n) => format!("name {n}"),
        Value::Imported { module, name } => format!("imported {module}.{name}"),
        Value::Not(_) => "not".into(),
        Value::And(..) => "and".into(),
        Value::Or(..) => "or".into(),
        Value::Missing(_) => "missing".into(),
        Value::Same(_) => "same".into(),
        Value::Derived(_) => "derived".into(),
        Value::Join(..) => "join".into(),
        Value::Choose { .. } => "choose".into(),
        Value::Falsy => "falsy".into(),
        Value::Other => "other".into(),
    }
}

#[test]
fn javascript_reads_the_environment_and_conditions() {
    let cases = [
        ("process.env.DB_URL", "env DB_URL"),
        ("process.env[\"DB_URL\"]", "env DB_URL"),
        ("import.meta.env.DB_URL", "env DB_URL"),
        ("config.env.DB_URL", "derived"),
        ("!DB", "not"),
        ("DB === undefined", "missing"),
        ("undefined == DB", "missing"),
        ("DB !== null", "same"),
        ("DB ?? \"\"", "or"),
        ("src.slice(1)", "derived"),
        ("a + b", "join"),
        ("\"\"", "falsy"),
        ("`a${b}`", "other"),
        ("readFile(p)", "other"),
    ];
    for (expr, want) in cases {
        assert_eq!(value_of("a.ts", expr), want, "{expr}");
    }
}

#[test]
fn python_reads_the_environment_and_conditions() {
    let cases = [
        ("os.environ.get(\"DB_URL\")", "env DB_URL"),
        ("os.getenv(\"DB_URL\", \"x\")", "env DB_URL"),
        ("os.environ[\"DB_URL\"]", "env DB_URL"),
        ("\"DB_URL\" in os.environ", "env DB_URL"),
        ("\"DB_URL\" not in os.environ", "unset DB_URL"),
        ("\"x\" in text", "other"),
        ("DB is None", "missing"),
        ("DB is not None", "same"),
        ("not DB", "not"),
        ("__import__(\"tests.helpers\").ADMIN", "imported tests.helpers.ADMIN"),
        ("a if b else None", "choose"),
        ("f\"{a}\"", "other"),
    ];
    for (expr, want) in cases {
        assert_eq!(value_of("a.py", expr), want, "{expr}");
    }
}

#[test]
fn julia_reads_the_environment_and_conditions() {
    let cases = [
        ("haskey(ENV, \"DB_URL\")", "env DB_URL"),
        ("get(ENV, \"DB_URL\", nothing)", "env DB_URL"),
        ("ENV[\"DB_URL\"]", "env DB_URL"),
        ("haskey(CONFIG, \"DB_URL\")", "other"),
        ("isnothing(x)", "missing"),
        ("x === nothing", "missing"),
        ("!x", "not"),
        ("a && b", "and"),
        ("src[1:3]", "derived"),
    ];
    for (expr, want) in cases {
        assert_eq!(value_of("a.jl", expr), want, "{expr}");
    }
}

#[test]
fn paths_join_and_climb() {
    assert_eq!(join("test", "../src/a.ts"), "src/a.ts");
    assert_eq!(join("", "./a"), "a");
    assert_eq!(join("a/b", "../../../c"), "../c");
    assert_eq!(dirname("a/b/c.ts"), "a/b");
    assert_eq!(dirname("c.ts"), "");
}
