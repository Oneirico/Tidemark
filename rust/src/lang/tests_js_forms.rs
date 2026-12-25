//! Valid JavaScript and TypeScript the released grammars call a syntax error
//! (#205), and the nearest code that is one. The patches are in
//! `vendor/tree-sitter-{javascript,typescript}`.
use std::time::Duration;

use super::{JAVASCRIPT, parse};

type Case = (&'static str, &'static str);

fn sexp(path: &str, text: &str) -> (bool, String) {
    let parsed = parse(&JAVASCRIPT, path, text, Duration::from_secs(5));
    (parsed.issues.is_empty(), parsed.tree.map(|t| t.root_node().to_sexp()).unwrap_or_default())
}

fn clean(cases: &[Case]) -> Vec<Case> {
    cases.iter().copied().filter(|(path, text)| sexp(path, text).0).collect()
}

const VALID_JS: &[Case] = &[
    ("a.js", "import { a } from 'x'\n(async () => {})()\n"),
    ("a.js", "import 'x' // c\n[1].map(f)\n"),
    ("a.js", "export * from 'x'\n`a`\n"),
    ("a.js", "import a from 'x'\n/re/.test(a)\n"),
    ("a.jsx", "import a from 'x'\n<div/>\n"),
    ("a.js", "let argv\n[a, argv] = f()\n"),
    ("a.js", "var self\n(function () {})()\n"),
    ("a.js", "class C {\n  #a\n  [b] = 1\n}\n"),
    ("a.js", "let a = 1\nin2(3)\n"),
    ("a.js", "let a = 1\ninstanceof_x()\n"),
    ("a.js", "import a from 'x'\nwith { type: 'json' }\n"),
    ("a.js", "export { a }\nfrom 'x'\n"),
    ("a.js", "import 'x'\nwith (a) {}\n"),
    ("a.js", "export { default as d } from './d.json' with { type: 'json' };\n"),
    ("a.js", "export { _null as null, a as function };\nimport { null as n } from 'x';\n"),
    ("a.jsx", "const a = <label for=\"x\" class=\"y\" xlink:for=\"z\">hi</label>;\n"),
];

const VALID_TS: &[Case] = &[
    ("a.ts", "interface P { abstract?: string; accessor: 1; abstract(): void }\n"),
    ("a.ts", "class C { abstract = 1; accessor() {} }\n"),
    ("a.ts", "abstract class C { abstract y: 1; static accessor x = 1; abstract accessor z: 1 }\n"),
    ("a.ts", "interface A {\n  a: string\n  in_point: number\n}\n"),
    ("a.ts", "type A = [symbol: Symbol, string?: string, readonly: boolean, keyof T, string?];\n"),
    ("a.ts", "export default abstract class { m() {} }\n"),
    ("a.ts", "export default function (a: number): string\nexport default function (a: any) { return a }\n"),
    ("a.ts", "export * from './d.json' with { type: 'json' };\n"),
    ("a.ts", "interface A<out O = unknown, in I = never, in out X = 1> {}\ntype C<out> = out;\n"),
    ("a.ts", "type A = { [K in keyof readonly any[]]?: boolean };\n"),
];

const BROKEN: &[Case] = &[
    ("a.js", "import { a } from 'x' (1)\n"),
    ("a.js", "import { a } from\n(1)\n"),
    ("a.js", "let argv [a] = f()\n"),
    ("a.js", "export { a as } from 'x'\n"),
    ("a.js", "export { a } from './d.json' with;\n"),
    ("a.js", "const null = 1;\n"),
    ("a.jsx", "const a = <label for=>hi</label>;\n"),
    ("a.jsx", "const a = <label for=\"x\" class=\"y>hi</label>;\n"),
    ("a.ts", "interface P { abstract?: }\n"),
    ("a.ts", "type A = [symbol: , string];\n"),
    ("a.ts", "export default abstract { m() {} }\n"),
    ("a.ts", "interface A<out in O extends> {}\n"),
    ("a.ts", "type A = keyof readonly;\n"),
];

#[test]
fn valid_javascript_the_released_grammar_rejected_parses_clean() {
    assert_eq!(clean(VALID_JS), VALID_JS);
}

#[test]
fn valid_typescript_the_released_grammar_rejected_parses_clean() {
    let as_tsx: Vec<Case> = VALID_TS.iter().map(|(_, text)| ("a.tsx", *text)).collect();
    assert_eq!(clean(VALID_TS), VALID_TS);
    assert_eq!(clean(&as_tsx), as_tsx);
}

#[test]
fn broken_code_near_those_forms_is_still_an_error() {
    assert_eq!(clean(BROKEN), []);
}

// Where an operator does fit, the next line still continues the statement.
#[test]
fn a_line_that_can_continue_an_expression_does() {
    for (text, kind) in [
        ("let a = b\n(1)\n", "call_expression"),
        ("let a = b\n[1]\n", "subscript_expression"),
        ("let a = b\nin c\n", "binary_expression"),
        ("let a\n= 1\n", "value: (number)"),
        ("let a\n, b\n", "(variable_declarator name: (identifier)) (variable_declarator"),
    ] {
        let (ok, tree) = sexp("a.js", text);
        assert!(ok && tree.contains(kind) && !tree.contains("expression_statement"), "{text}{tree}");
    }
}
