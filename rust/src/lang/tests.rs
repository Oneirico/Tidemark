use super::*;

const BUDGET: Duration = Duration::from_secs(5);

fn lines(text: &str) -> Vec<String> {
    text.split('\n').map(str::to_owned).collect()
}

fn code(path: &str, text: &str) -> Vec<String> {
    let parsed = parse(&JAVASCRIPT, path, text, BUDGET);
    assert!(parsed.issues.is_empty(), "{path}: {:?}", parsed.issues);
    blank_comments(&lines(text), &parsed.comments)
}

#[test]
fn every_grammar_loads_on_this_runtime() {
    for ext in [".js", ".ts", ".tsx"] {
        let language = javascript::grammar(ext).unwrap();
        assert!(Parser::new().set_language(&language).is_ok(), "{ext}: ABI {}", language.abi_version());
    }
}

#[test]
fn every_claimed_extension_has_a_grammar() {
    for ext in JAVASCRIPT.extensions {
        assert!(javascript::grammar(ext).is_some(), "{ext}");
    }
}

#[test]
fn errors_and_missing_nodes_come_in_source_order() {
    let parsed = parse(&JAVASCRIPT, "a.js", "ok();\nf(;\nok();\nconst x = {\n", BUDGET);
    assert!(parsed.tree.is_some());
    assert!(!parsed.timed_out);
    assert_eq!(parsed.issues.first().map(|i| i.line), Some(2));
    let seen: Vec<u32> = parsed.issues.iter().map(|i| i.line).collect();
    assert!(seen.windows(2).all(|w| w[0] <= w[1]), "{seen:?}");
}

#[test]
fn a_missing_token_is_reported_as_missing() {
    let parsed = parse(&JAVASCRIPT, "a.js", "ok();\nconst a = (1 + 2;\n", BUDGET);
    assert_eq!(parsed.issues, vec![ParseIssue { problem: ParseProblem::Missing, line: 2 }]);
}

#[test]
fn the_extension_picks_the_grammar() {
    // A cast in TypeScript, JSX in TSX: each fails in the other's grammar.
    let cast = "const a = <number>b;\n";
    assert!(parse(&JAVASCRIPT, "a.ts", cast, BUDGET).issues.is_empty());
    assert!(!parse(&JAVASCRIPT, "a.tsx", cast, BUDGET).issues.is_empty());
    let jsx = "const v = <div>hi</div>;\n";
    assert!(parse(&JAVASCRIPT, "a.tsx", jsx, BUDGET).issues.is_empty());
    assert!(!parse(&JAVASCRIPT, "a.ts", jsx, BUDGET).issues.is_empty());
    assert!(parse(&JAVASCRIPT, "a.mts", "let a: string = '';\n", BUDGET).issues.is_empty());
    assert!(parse(&JAVASCRIPT, "a.cjs", "module.exports = 1;\n", BUDGET).issues.is_empty());
}

#[test]
fn a_tiny_budget_on_a_large_file_times_out() {
    let text = "let a = [1, 2, 3].map((x) => x * 2);\n".repeat(50_000);
    let started = Instant::now();
    let parsed = parse(&JAVASCRIPT, "big.js", &text, Duration::from_millis(1));
    assert!(parsed.timed_out);
    assert!(parsed.tree.is_none());
    assert!(parsed.issues.is_empty() && parsed.comments.is_empty());
    assert!(started.elapsed() < Duration::from_secs(1), "{:?}", started.elapsed());
}

#[test]
fn a_regex_or_template_is_not_a_comment() {
    let text = "const re = /\\/\\/ and \\/\\*/g;\nconst t = `/* no ${'//'} */`;\n";
    assert_eq!(code("a.js", text), lines(text));
}

#[test]
fn jsx_text_is_not_a_comment() {
    let text = "const v = <p>// not a comment</p>;\n";
    assert_eq!(code("a.jsx", text), lines(text));
}

#[test]
fn line_and_block_comments_are_blanked_across_lines() {
    let text = "// tidemark: allow x reason\nconst a = 1; /* one\n two */ const b = 2;\nconst c = 3;";
    assert_eq!(
        code("a.ts", text),
        vec![
            " ".repeat("// tidemark: allow x reason".len()),
            format!("const a = 1; {}", " ".repeat("/* one".len())),
            format!("{} const b = 2;", " ".repeat(" two */".len())),
            "const c = 3;".to_owned(),
        ]
    );
}

#[test]
fn a_hash_bang_line_is_blanked() {
    let text = "#!/usr/bin/env node\nconsole.log(1);\n";
    let parsed = parse(&JAVASCRIPT, "cli.mjs", text, BUDGET);
    assert_eq!(parsed.comments.len(), 1);
    assert_eq!(code("cli.mjs", text)[0], " ".repeat(19));
}

#[test]
fn blanking_is_per_character_so_columns_hold() {
    let text = "/* é → ü */ const é = 1; // ✓ done\n";
    let out = code("a.js", text);
    assert_eq!(out.len(), 2);
    assert_eq!(out[0].chars().count(), text.split('\n').next().unwrap().chars().count());
    assert_eq!(out[0].trim(), "const é = 1;");
    assert_eq!(out[0].find("const"), Some(12));
}

#[test]
fn comment_spans_carry_their_lines() {
    let parsed = parse(&JAVASCRIPT, "a.js", "a();\n/* x\n y */\n// z\n", BUDGET);
    let rows: Vec<(usize, usize)> = parsed.comments.iter().map(|c| (c.start_line, c.end_line)).collect();
    assert_eq!(rows, vec![(1, 2), (3, 3)]);
}

#[test]
fn packs_resolve_by_extension() {
    assert_eq!(pack_of("src/a/b.tsx").map(|p| p.id), Some("javascript"));
    assert!(pack_of("README.md").is_none());
    assert!(pack_of("Makefile").is_none());
}

// Valid TypeScript the released grammar (0.23.2) reads as a syntax error; the
// copy in vendor/tree-sitter-typescript carries the upstream fixes. A compiling
// file reported as broken is a false positive, the bug ADR-0003 §5 names.
#[test]
fn current_typescript_parses_clean() {
    let cases = [
        "export type * from \"./model\";\nexport type * as Model from \"./model\";\n",
        "const rows = await tx.$queryRaw<{ id: string }[]>`select 1`;\nsql<string[]>`x`.execute(db);\n",
        "const f = (s: import(\"./a\").B[]) => s;\nconst g = h<typeof import(\"m\")>();\nconst k = h<import(\"m\").X>();\n",
        "let a: import(\"m\").T[] = [];\nlet b: keyof import(\"m\").T;\ntype C = import(\"m\").T | import(\"n\").U[];\n",
        "let a: import(\"m\").Doc<string>;\nlet b: import(\"m\").N.Doc<string>[] = [];\nf<import(\"m\").Doc<T>>();\n",
    ];
    for path in ["a.ts", "a.tsx"] {
        for text in cases {
            let parsed = parse(&JAVASCRIPT, path, text, BUDGET);
            assert!(parsed.issues.is_empty(), "{path}: {text}{:?}", parsed.issues);
        }
    }
}

// The nearest true positives: what still is not TypeScript stays an error.
#[test]
fn broken_typescript_near_the_fixes_is_still_an_error() {
    for text in [
        "export type * from;\n",
        "const r = sql<{ id: string }`x`;\n",
        "const f = (s: import(\"./a\").) => s;\n",
        "let a: import(\"m\").Doc<;\n",
        "let a: import(\"m\").Doc<string;\n",
        "let a: import(\"m\").<string>;\n",
        "type A = import(\"m\").Doc<string>.X;\n",
    ] {
        assert!(!parse(&JAVASCRIPT, "a.ts", text, BUDGET).issues.is_empty(), "{text}");
    }
}

// `using` is a keyword only before a declared name; as a value it is a
// plain name, in every dialect. vendor/tree-sitter-{javascript,typescript}.
#[test]
fn using_is_a_name_outside_a_declaration() {
    let text = "using(x);\ng(using);\nusing.a = 1;\nlet z = using + 1;\nusing x = f();\nawait using y = g();\n";
    for path in ["a.js", "a.jsx", "a.ts", "a.tsx"] {
        let parsed = parse(&JAVASCRIPT, path, text, BUDGET);
        assert!(parsed.issues.is_empty(), "{path}: {:?}", parsed.issues);
        let tree = parsed.tree.unwrap();
        let first = tree.root_node().named_child(0).unwrap().named_child(0).unwrap();
        assert_eq!(first.kind(), "call_expression", "{path}");
    }
}

// A `&` that starts no character reference is text, as TypeScript and
// Babel read it; one that does is still a reference.
#[test]
fn a_bare_ampersand_in_jsx_text_is_text() {
    let text = "export const A = () => <a href=\"/x\">Roles & access &amp; more&nope</a>;\n";
    for path in ["a.jsx", "a.tsx"] {
        let parsed = parse(&JAVASCRIPT, path, text, BUDGET);
        assert!(parsed.issues.is_empty(), "{path}: {:?}", parsed.issues);
        let sexp = parsed.tree.unwrap().root_node().to_sexp();
        assert!(sexp.contains("(jsx_text) (html_character_reference) (jsx_text)"), "{path}: {sexp}");
    }
}

// An import type with arguments is a generic type wherever a type stands;
// after `as` it was read, without an error, as a call's arguments.
#[test]
fn an_import_type_with_arguments_is_a_generic_type() {
    for text in ["let a: import(\"m\").Doc<string>;\n", "const a = x as import(\"m\").Doc<string>;\n"] {
        for path in ["a.ts", "a.tsx"] {
            let sexp = parse(&JAVASCRIPT, path, text, BUDGET).tree.unwrap().root_node().to_sexp();
            assert!(sexp.contains("(generic_type name: (member_expression"), "{path}: {sexp}");
        }
    }
}

// The same in an attribute's string, whose text is one node up to a reference.
#[test]
fn a_bare_ampersand_in_a_jsx_attribute_is_text() {
    for path in ["a.jsx", "a.tsx"] {
        for (value, parts) in [
            ("\"?a=1&b=2\"", "(string_fragment)"),
            ("'?a=1&b=2'", "(string_fragment)"),
            ("\"R&D & more &\"", "(string_fragment)"),
            ("\"&&amp;b&nope\"", "(string_fragment) (html_character_reference) (string_fragment)"),
            ("\"&#x26;\"", "(html_character_reference)"),
        ] {
            let parsed = parse(&JAVASCRIPT, path, &format!("const a = <a href={value} id=\"b\">x</a>;\n"), BUDGET);
            assert!(parsed.issues.is_empty(), "{path}: {value} {:?}", parsed.issues);
            let sexp = parsed.tree.unwrap().root_node().to_sexp();
            assert!(sexp.contains(&format!("(string {parts})) attribute:")), "{path}: {value} {sexp}");
        }
    }
}

// The nearest true positives: a broken call, a declaration with no name and an
// unclosed element are still errors.
#[test]
fn broken_code_near_the_using_and_jsx_fixes_is_still_an_error() {
    for (path, text) in [
        ("a.js", "using(x;\n"),
        ("a.ts", "using(x;\n"),
        ("a.js", "using = ;\n"),
        ("a.ts", "using = ;\n"),
        ("a.jsx", "const a = <a>Roles & access</a;\n"),
        ("a.tsx", "const a = <a>Roles & access</a;\n"),
        ("a.tsx", "const a = <a>Roles & {</a>;\n"),
        ("a.jsx", "const a = <a href=\"?a=1&b=2>x</a>;\n"),
        ("a.tsx", "const a = <a href=\"?a=1&b=2>x</a>;\n"),
        ("a.tsx", "const a = <a href='?a=1&b=2\">x</a>;\n"),
        ("a.tsx", "const a = <a href=?a=1&b=2>x</a>;\n"),
    ] {
        assert!(!parse(&JAVASCRIPT, path, text, BUDGET).issues.is_empty(), "{path}: {text}");
    }
}

// A NUL is a valid character in a string; tree-sitter alone would stop there.
#[test]
fn a_nul_inside_a_string_is_not_a_syntax_error() {
    let text = "const k = `${a}\0${b}`;\nconst [x, y] = k.split(\"\0\");\n";
    for path in ["a.js", "a.ts"] {
        let parsed = parse(&JAVASCRIPT, path, text, BUDGET);
        assert!(parsed.issues.is_empty(), "{path}: {:?}", parsed.issues);
    }
}

// The nearest true positive: replacing NUL must not hide a real error after it.
#[test]
fn an_error_after_a_nul_is_still_found_on_its_line() {
    let parsed = parse(&JAVASCRIPT, "a.js", "const k = \"\0\";\nconst = ;\n", BUDGET);
    assert_eq!(parsed.issues.first().map(|i| i.line), Some(2));
}

#[test]
fn every_pack_grammar_loads_and_claims_its_extensions() {
    for pack in packs() {
        for ext in pack.extensions {
            let language = (pack.grammar)(ext).unwrap_or_else(|| panic!("{}: {ext}", pack.id));
            assert!(Parser::new().set_language(&language).is_ok(), "{ext}: ABI {}", language.abi_version());
            assert_eq!(pack_of(&format!("x/a{ext}")).map(|p| p.id), Some(pack.id));
        }
    }
}

#[test]
fn a_docstring_is_blanked_and_a_string_statement_elsewhere_is_not() {
    let text = "\"\"\"Module.\"\"\"\ndef f():\n    \"\"\"Doc.\"\"\"\n    x = 1\n    \"not a docstring\"\n";
    let parsed = parse(&PYTHON, "a.py", text, BUDGET);
    assert!(parsed.issues.is_empty(), "{:?}", parsed.issues);
    let code = blank_comments(&lines(text), &parsed.comments);
    assert_eq!(code[0].trim(), "");
    assert_eq!(code[2].trim(), "");
    assert_eq!(code[4].trim(), "\"not a docstring\"");
}

#[test]
fn comments_are_blanked_in_every_pack() {
    for (path, text) in [("a.py", "x = 1  # c\n"), ("a.jl", "x = 1 # c\n#= b =#\n"), ("a.sh", "x=1 # c\n")] {
        let parsed = parse(pack_of(path).unwrap(), path, text, BUDGET);
        assert!(parsed.issues.is_empty(), "{path}: {:?}", parsed.issues);
        let code = blank_comments(&lines(text), &parsed.comments);
        assert!(code.iter().all(|l| !l.contains('#')), "{path}: {code:?}");
    }
}

#[test]
fn a_fence_names_a_pack_by_its_first_word() {
    assert_eq!(super::pack_of_fence("bash").map(|p| p.id), Some(BASH.id));
    assert_eq!(super::pack_of_fence("TypeScript title=x.ts").map(|p| p.id), Some(JAVASCRIPT.id));
    assert_eq!(super::pack_of_fence("py{.line-numbers}").map(|p| p.id), Some(PYTHON.id));
    // A fence that names no pack's language, or none at all.
    assert!(super::pack_of_fence("text").is_none());
    assert!(super::pack_of_fence("").is_none());
}
