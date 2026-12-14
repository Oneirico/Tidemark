//! The Go pack's `mutation` capability, through `tidemark mutate`'s operators:
//! what it guards, what it must leave alone because Go would refuse to compile
//! the mutant, and that every mutant it plants still parses as Go.
use std::path::PathBuf;
use std::time::Duration;

use crate::checks::context::SourceFile;
use crate::checks::finding::Scope;
use crate::lang::{GO, parse};
use crate::mutate::operators::mutants_of;

const SRC: &str = "package gate

import \"strings\"

func Allow(req *Req) []string {
\tparts := []string{req.Name}
\tvar n = 0
\tcheck(req)
\tparts = gate(parts)
\treq.Name = strings.ToUpper(req.Name)
\tn++
\tn += 1
\tch <- n
\tdefer close(ch)
\tgo audit(req)
\tif req.Admin {
\t\treturn parts
\t}
\tif req.Root {
\t\treturn nil
\t} else {
\t\treturn parts
\t}
\treturn parts
}

func Deny(req *Req) {
\tcheck(req)
\treturn
}

func Must(err error) int {
\tif err != nil {
\t\tpanic(err)
\t}
\tswitch {
\tcase err == nil:
\t\treturn 1
\t\t// unreachable, and said so
\t}
\tpanic(err)
}
";

fn file(text: &str) -> SourceFile {
    SourceFile::new(PathBuf::from("gate.go"), "gate.go".to_owned(), &GO, false, Scope::Runtime, text.to_owned())
}

/// The mutants of the line holding `code`, as `op: text` trimmed.
fn ops(code: &str) -> Vec<String> {
    let f = file(SRC);
    let i = f.raw.iter().position(|l| l.trim() == code).unwrap();
    mutants_of(&f, i).into_iter().map(|m| format!("{}: {}", m.op, m.text.trim())).collect()
}

#[test]
fn a_statement_that_declares_nothing_is_guarded_and_a_self_reassignment_discarded() {
    assert_eq!(ops("check(req)"), ["guard: if false { check(req) }"]);
    assert_eq!(ops("parts = gate(parts)"), ["guard: if false { parts = gate(parts) }", "discard: _ = gate(parts)"]);
    assert_eq!(
        ops("req.Name = strings.ToUpper(req.Name)"),
        ["guard: if false { req.Name = strings.ToUpper(req.Name) }", "discard: _ = strings.ToUpper(req.Name)",]
    );
    assert_eq!(ops("n++"), ["guard: if false { n++ }"]);
    assert_eq!(ops("n += 1"), ["guard: if false { n += 1 }"]);
    assert_eq!(ops("ch <- n"), ["guard: if false { ch <- n }"]);
    assert_eq!(ops("defer close(ch)"), ["guard: if false { defer close(ch) }"]);
    assert_eq!(ops("go audit(req)"), ["guard: if false { go audit(req) }"]);
}

#[test]
fn a_declaration_is_never_guarded_its_names_are_used_below() {
    assert_eq!(ops("parts := []string{req.Name}"), Vec::<String>::new());
    assert_eq!(ops("var n = 0"), Vec::<String>::new());
}

#[test]
fn a_return_is_guarded_only_where_it_cannot_be_what_ends_the_function() {
    let f = file(SRC);
    let at =
        |code: &str| f.raw.iter().enumerate().filter(|(_, l)| l.trim() == code).map(|(i, _)| i).collect::<Vec<_>>();
    let guarded = |i: usize| mutants_of(&f, i).iter().any(|m| m.op == "guard");
    // `return parts`: in an `if` with no `else`; in an `else`; last in `Allow`.
    assert_eq!(at("return parts").into_iter().map(guarded).collect::<Vec<_>>(), [true, false, false]);
    // In the `if` of an `if … else`: the pair may be what ends the function.
    assert!(!guarded(at("return nil")[0]));
    // A function with no results needs no terminating statement.
    assert_eq!(ops("return"), ["guard: if false { return }"]);
    // `panic` in an `if` with no `else` may go; the last one, and a `return`
    // last in a `case` (a comment after it is no statement), may not.
    assert_eq!(at("panic(err)").into_iter().map(guarded).collect::<Vec<_>>(), [true, false]);
    assert!(!guarded(at("return 1")[0]));
}

#[test]
fn a_dropped_value_needs_one_name_a_plain_equals_and_a_value_that_reads_it() {
    let one = |src: &str| {
        let f = file(src);
        mutants_of(&f, 3).into_iter().map(|m| m.op).collect::<Vec<_>>()
    };
    assert_eq!(one("package p\n\nfunc f() {\n\tx = g(y)\n}\n"), ["guard"]);
    assert_eq!(one("package p\n\nfunc f() {\n\tx, y = g(x)\n}\n"), ["guard"]);
    assert_eq!(one("package p\n\nfunc f() {\n\tx = g(x)\n}\n"), ["guard", "discard"]);
}

#[test]
fn a_statement_that_is_not_the_whole_line_is_left_to_the_flips() {
    // An `if`'s initializer, a `for`'s post statement, a `select` case: not alone in a list of statements.
    let src = "package p\n\nfunc f() {\n\tif err := g(); err != nil {\n\t}\n\tselect {\n\tcase ch <- 1:\n\t}\n}\n";
    let f = file(src);
    let ops: Vec<String> = (0..f.raw.len()).flat_map(|i| mutants_of(&f, i)).map(|m| m.op).collect();
    assert_eq!(ops, ["flip !="]);
}

#[test]
fn every_mutant_planted_in_go_still_parses_as_go() {
    let f = file(SRC);
    let mut planted = 0;
    for i in 0..f.raw.len() {
        for m in mutants_of(&f, i) {
            let mut lines = f.raw.clone();
            lines[i] = m.text.clone();
            let text = lines.join("\n");
            let parsed = parse(&GO, "gate.go", &text, Duration::from_secs(5));
            assert!(parsed.issues.is_empty(), "{} on line {}: {:?}\n{text}", m.op, i + 1, parsed.issues);
            planted += 1;
        }
    }
    assert!(planted >= 15, "{planted}");
}
