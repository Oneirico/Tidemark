//! The forms the released Julia grammar read as syntax errors, or as the wrong
//! tree, and that the patched copy reads as Julia does
//! (vendor/tree-sitter-julia/TIDEMARK.md).
use std::time::Duration;

use crate::lang::{JULIA, parse};

const BUDGET: Duration = Duration::from_secs(5);

fn sexp(text: &str) -> String {
    let parsed = parse(&JULIA, "a.jl", text, BUDGET);
    assert!(parsed.issues.is_empty(), "{text}: {:?}", parsed.issues);
    parsed.tree.unwrap().root_node().to_sexp()
}

fn issues(text: &str) -> usize {
    parse(&JULIA, "a.jl", text, BUDGET).issues.len()
}

#[test]
fn the_grammar_loads_on_this_runtime() {
    let language = super::grammar(".jl").unwrap();
    assert!(tree_sitter::Parser::new().set_language(&language).is_ok(), "ABI {}", language.abi_version());
}

// `Meta.parse` reads `p || @m(a, b = 1, c = 2)`. The released grammar
// failed on two keyword arguments and misread one as `(p || @m a b) = 1`.
#[test]
fn a_macro_call_after_an_operator_keeps_its_keyword_arguments() {
    let call = "(binary_expression (identifier) (operator) (macrocall_expression \
                (macro_identifier (identifier)) (macro_argument_list (identifier)";
    let one = "(assignment (identifier) (operator) (integer_literal))";
    assert_eq!(sexp("p || @m a b=1\n"), format!("(source_file {call} {one}))))"));
    assert_eq!(sexp("p || @m a b=1 c=2\n"), format!("(source_file {call} {one} {one}))))"));
    let warn = "p && @warn \"stale\" caller=\"c\" path=path\n";
    assert_eq!(sexp(warn).matches("(assignment ").count(), 2, "{warn}");
    // The right side keeps its tuple, as Julia reads `@inline f(x) = a, b`.
    let tuple = sexp("@inline f(x) = a, b\n");
    assert!(tuple.starts_with("(source_file (macrocall_expression"), "{tuple}");
    assert!(tuple.contains("(operator) (open_tuple (identifier) (identifier))"), "{tuple}");
    // A number juxtaposed with a call is still one argument.
    let test = sexp("@test f(x) ≈ y rtol=3eps(Float64)\n");
    assert!(test.contains("(assignment (identifier) (operator) (juxtaposition_expression"), "{test}");
    // Where nothing was ambiguous the tree is what it was.
    let statement = sexp("@m a b=1 c=2\n");
    assert!(statement.starts_with("(source_file (macrocall_expression"), "{statement}");
    assert_eq!(statement.matches("(assignment ").count(), 2);
}

// The nearest neighbour: outside a macro call, `=` still binds loosest.
#[test]
fn an_assignment_after_an_operator_still_takes_the_whole_left_side() {
    assert!(sexp("p || b = 1\n").starts_with("(source_file (assignment (binary_expression"));
}

// A keyword quoted as a symbol, wherever the keyword itself could also
// follow a bare `:` (a comprehension's `for`, a matrix row's `quote`).
#[test]
fn a_quoted_keyword_is_a_symbol_in_any_list() {
    for form in ["f(x, :for)\n", "f(:for)\n", "[:for]\n", "(:for, 1)\n", "[:if, :for]\n", "[:begin, :quote]\n"] {
        assert!(sexp(form).contains("(quote_expression (identifier))"), "{form}");
    }
    // The released grammar read this `:end` as a bare `:` and the `end` of
    // the block, with no error.
    let ret = sexp("if a\n    return x, :end\nend\n");
    assert!(ret.contains("(open_tuple (identifier) (quote_expression (identifier)))"), "{ret}");
    // `:format` is a symbol named format, not `:for` and `mat`.
    assert!(sexp("f(x, :format)\n").contains("(argument_list (identifier) (quote_expression (identifier)))"));
    // A range to `end` and a comprehension are what they were.
    assert!(!sexp("a[1:end]\n").contains("quote_expression"));
    assert!(sexp("[i for i in 1:3]\n").contains("comprehension_expression"));
}

// The nearest true positives: a keyword with nothing quoting it, and a symbol
// with nothing after its colon, are still errors.
#[test]
fn broken_julia_near_the_fixes_is_still_an_error() {
    for broken in ["f(x, for)\n", "f(x, :)for\n", "p || @m a b=1 c=2)\n", "[:for\n"] {
        assert!(issues(broken) > 0, "{broken}");
    }
}
