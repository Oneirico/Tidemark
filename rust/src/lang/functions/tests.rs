use std::time::Duration;

use super::*;
use crate::lang::{JAVASCRIPT, JULIA, PYTHON, RUST, pack_of, parse};

/// (name, first line 1-based, last line 1-based, params) of each function.
fn found(path: &str, text: &str) -> Vec<(String, usize, usize, usize)> {
    let pack = pack_of(path).unwrap();
    let parsed = parse(pack, path, text, Duration::from_secs(5));
    assert!(parsed.issues.is_empty(), "{path}: {:?}", parsed.issues);
    functions_of(pack, parsed.tree.as_ref().unwrap(), text)
        .into_iter()
        .map(|f| (f.name, f.span.start_line + 1, f.span.end_line + 1, f.params))
        .collect()
}

fn f(name: &str, from: usize, to: usize, params: usize) -> (String, usize, usize, usize) {
    (name.to_owned(), from, to, params)
}

#[test]
fn javascript_names_a_function_by_what_it_is_bound_to() {
    let text = "function load(a, b) {\n  return a;\n}\nconst read = async (p) => {\n  return p;\n};\nconst one = x => x;\nclass Store {\n  get(key) { return key; }\n  put = (k, v) => k;\n}\nconst o = { save: function () {} };\nthis.close = () => {};\n[1].map(function () {});\n";
    assert_eq!(
        found("a.js", text),
        vec![
            f("load", 1, 3, 2),
            f("read", 4, 6, 1),
            f("one", 7, 7, 1),
            f("get", 9, 9, 1),
            f("put", 10, 10, 2),
            f("save", 12, 12, 0),
            f("this.close", 13, 13, 0),
            f(ANONYMOUS, 14, 14, 0),
        ]
    );
}

#[test]
fn a_control_block_is_not_a_function() {
    // The line scanner had to tell `if (…) {` from `load(…) {`; the tree does.
    assert_eq!(found("a.js", "if (a) {\n  b();\n}\nfor (const x of y) {}\nwhile (z) {}\n"), vec![]);
}

#[test]
fn a_typescript_signature_has_no_body_and_is_not_a_function() {
    let text = "function f(a: string): void;\nfunction f(a: unknown): void {\n  return;\n}\ninterface I { m(x: number): string }\nabstract class A { abstract m(): void; n(): void {} }\n";
    assert_eq!(found("a.ts", text), vec![f("f", 2, 4, 1), f("n", 6, 6, 0)]);
}

#[test]
fn nested_functions_are_listed_with_their_holder_outermost_first() {
    assert_eq!(
        found("a.tsx", "function A() {\n  const h = () => <b/>;\n  return h;\n}\n"),
        vec![f("A", 1, 4, 0), f("h", 2, 2, 0)]
    );
}

#[test]
fn python_counts_every_kind_of_parameter_and_skips_lambdas() {
    let text =
        "def f(a, *b, c=1, **d):\n    return a\n\nclass C:\n    async def m(self):\n        pass\n\nx = lambda y: y\n";
    assert_eq!(found("a.py", text), vec![f("f", 1, 2, 4), f("m", 5, 6, 1)]);
}

#[test]
fn julia_reads_long_short_macro_and_arrow_forms() {
    let text = "function f(a, b::Int; c=1)\n  a\nend\ng(x) = x + 1\nh = (x, y) -> x\nfunction Base.show(io::IO, x::T) where T\nend\nmacro m(e)\n  e\nend\nfunction (s::S)(x)\nend\n";
    assert_eq!(
        found("a.jl", text),
        vec![
            f("f", 1, 3, 3),
            f("g", 4, 4, 1),
            f(ANONYMOUS, 5, 5, 2),
            f("Base.show", 6, 7, 2),
            f("m", 8, 10, 1),
            f(ANONYMOUS, 11, 12, 1),
        ]
    );
}

#[test]
fn an_indexed_assignment_in_julia_is_not_a_function() {
    assert_eq!(found("a.jl", "a[i] = 1\nx = f(1)\n"), vec![]);
}

// Shell had no functions before #93; a call of one is a command, not a definition.
#[test]
fn a_shell_function_is_found_and_a_command_named_like_one_is_not() {
    let names: Vec<String> = found("a.sh", "f() { echo; }\nf\necho f\n").into_iter().map(|t| t.0).collect();
    assert_eq!(names, ["f"]);
}

#[test]
fn each_pack_with_functions_has_them() {
    for pack in [&JAVASCRIPT, &PYTHON, &JULIA, &RUST] {
        assert!(pack.caps.functions.is_some(), "{}", pack.id);
    }
}

#[test]
fn rust_names_a_method_by_its_type_and_skips_signatures() {
    let text = "impl<T> Check for Size<T> {\n    fn run(&self, a: u8, b: &str) -> u8 {\n        1\n    }\n}\ntrait T {\n    fn d(&self) {}\n    fn s(&self);\n}\nfn f() {\n    let c = |x, y| x + y;\n}\nmod m {\n    fn g() {}\n}\n";
    assert_eq!(
        found("a.rs", text),
        vec![
            f("Size::run", 2, 4, 2),
            f("T::d", 7, 7, 0),
            f("f", 10, 12, 0),
            f(ANONYMOUS, 11, 11, 2),
            f("g", 14, 14, 0),
        ]
    );
}
