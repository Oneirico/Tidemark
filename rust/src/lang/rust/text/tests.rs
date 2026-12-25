use std::collections::BTreeSet;
use std::time::Duration;

use tree_sitter::Tree;

use crate::lang::text::{Fault, Handler, Site, each_node, literals};
use crate::lang::{RUST, captures, compile, parse, text_of};

fn tree(text: &str) -> Tree {
    let parsed = parse(&RUST, "a.rs", text, Duration::from_secs(5));
    assert!(parsed.issues.is_empty(), "{:?}\n{text}", parsed.issues);
    parsed.tree.unwrap()
}

fn cap() -> &'static crate::lang::text::Text {
    RUST.caps.text.unwrap()
}

/// `kind@line` for every hatch, one per line and kind, as the check counts them.
fn hatches(text: &str) -> Vec<String> {
    let tree = tree(text);
    let mut hits = BTreeSet::new();
    for h in cap().hatches {
        match h.site {
            Site::Query(q) => {
                for m in captures(&RUST, "a.rs", &tree, text, q) {
                    hits.insert((m.get("hatch").unwrap().start_position().row + 1, h.kind));
                }
            }
            Site::Node(is) => each_node(&tree, |n| {
                if is(&n, text) {
                    hits.insert((n.start_position().row + 1, h.kind));
                }
            }),
            Site::Comment(_) | Site::Directive(_) => panic!("{}: Rust writes no hatch as a comment", h.kind),
        }
    }
    hits.into_iter().map(|(line, kind)| format!("{kind}@{line}")).collect()
}

/// `@name` and, when the query has one, `@value`'s contents.
fn env(query: &'static str, text: &str) -> Vec<(String, Option<String>)> {
    let tree = tree(text);
    captures(&RUST, "a.rs", &tree, text, query)
        .iter()
        .map(|m| {
            let value = m.get("value").map(|v| {
                let (from, to) = (cap().literal)(&v, text).unwrap();
                text[from..to].to_owned()
            });
            (text_of(&m.get("name").unwrap(), text).to_owned(), value)
        })
        .collect()
}

fn reads(text: &str) -> Vec<String> {
    env(cap().env_reads.unwrap(), text).into_iter().map(|(n, _)| n).collect()
}

fn defaults(text: &str) -> Vec<(String, String)> {
    env(cap().env_defaults.unwrap(), text).into_iter().map(|(n, v)| (n, v.unwrap())).collect()
}

fn handlers(text: &str) -> Vec<Handler> {
    let tree = tree(text);
    let mut out = Vec::new();
    each_node(&tree, |n| out.extend((cap().handler.unwrap())(&n, text)));
    out
}

/// `fault@line key` for every handler.
fn handled(text: &str) -> Vec<String> {
    handlers(text)
        .iter()
        .map(|h| {
            let fault = if h.fault == Fault::Broad { "broad" } else { "swallowed" };
            format!("{fault}@{} {}", h.row + 1, h.key)
        })
        .collect()
}

fn pairs(
    text: &str,
    of: for<'t> fn(&tree_sitter::Node<'t>, &str) -> Option<crate::lang::text::Pair<'t>>,
) -> Vec<String> {
    let tree = tree(text);
    let mut out = Vec::new();
    each_node(&tree, |n| {
        if let Some((a, b)) = of(&n, text) {
            out.push(format!("{} {}", text_of(&a, text), text_of(&b, text)));
        }
    });
    out
}

#[test]
fn every_query_compiles_on_the_grammar() {
    let mut queries = vec![cap().comments, cap().env_reads.unwrap(), cap().env_defaults.unwrap()];
    queries.extend(cap().hatches.iter().filter_map(|h| match h.site {
        Site::Query(q) => Some(q),
        _ => None,
    }));
    for q in queries {
        assert_eq!(compile(&RUST, "a.rs", q), Ok(()));
    }
}

#[test]
fn lint_suppressions_weigh_by_their_reach() {
    let text = "#![allow(dead_code)]\n#![cfg_attr(test, allow(clippy::unwrap_used))]\n#![expect(unused)]\n\
                #[allow(clippy::foo, reason = \"why\")]\nfn a() {}\n#[cfg_attr(feature = \"x\", allow(unused))]\nfn b() {}\n\
                #[expect(unused)]\nfn c() {}\n";
    assert_eq!(
        hatches(text),
        [
            "lint-allow-module@1",
            "lint-allow-module@2",
            "lint-expect@3",
            "lint-allow@4",
            "lint-allow@6",
            "lint-expect@8"
        ]
    );
    let severities: Vec<_> = cap().hatches.iter().map(|h| (h.kind, h.level)).collect();
    assert!(severities.contains(&("lint-allow-module", crate::lang::text::Level::Medium)));
    assert!(severities.contains(&("unsafe", crate::lang::text::Level::High)));
}

#[test]
fn a_hatch_in_a_string_or_a_comment_is_prose() {
    let text = "/// Write `#[allow(unused)]` or `#[ignore]` to silence it; `unsafe { }` too.\n\
                //! #![allow(dead_code)]\n\
                // #[cfg(any())]\n\
                /* unsafe impl Send for X {} */\n\
                #[doc = \"#[allow(unused)]\"]\n\
                const S: &str = \"#[ignore] unsafe { a() } #![allow(x)]\";\n\
                const R: &str = r#\"#[expect(x)]\"#;\n";
    assert!(hatches(text).is_empty(), "{:?}", hatches(text));
}

#[test]
fn an_allow_in_test_code_counts_as_anywhere_else() {
    // The check scans tests: a suppression there is still a deferred decision.
    let text = "#[cfg(test)]\nmod tests {\n    #[allow(clippy::unwrap_used)]\n    #[test]\n    fn a() {}\n}\n";
    assert_eq!(hatches(text), ["lint-allow@3"]);
}

#[test]
fn an_ignored_test_is_skipped_and_a_test_or_a_cfg_is_not() {
    let text = "#[test]\n#[ignore]\nfn a() {}\n#[test]\n#[ignore = \"slow\"]\nfn b() {}\n\
                #[test]\n#[cfg(test)]\n#[should_panic]\nfn c() {}\n#[cfg_attr(not(ci), ignore)]\nfn d() {}\n";
    assert_eq!(hatches(text), ["test-skip@2", "test-skip@5"]);
}

#[test]
fn unsafe_blocks_functions_and_impls_are_high_and_a_declared_contract_is_not() {
    let text = "fn a() { unsafe { b() } }\nunsafe fn c() {}\npub unsafe extern \"C\" fn d() {}\n\
                unsafe impl Send for X {}\nunsafe trait T {}\ntrait U { unsafe fn e(); }\nfn f(p: unsafe fn()) {}\n";
    assert_eq!(hatches(text), ["unsafe@1", "unsafe@2", "unsafe@3", "unsafe@4"]);
}

#[test]
fn a_cfg_that_is_never_true_is_switched_off_and_one_that_can_be_is_not() {
    let text = "#[cfg(any())]\nfn a() {}\n#[cfg( not( all( ) ) )]\nfn b() {}\n#![cfg(any())]\n\
                #[cfg(all())]\nfn c() {}\n#[cfg(any(unix))]\nfn d() {}\n#[cfg(test)]\nfn e() {}\n";
    // An inner attribute after an item does not parse; the module form is checked on its own.
    let text = text.replace("#![cfg(any())]\n", "");
    assert_eq!(hatches(&text), ["cfg-off@1", "cfg-off@3"]);
    assert_eq!(hatches("#![cfg(any())]\nfn a() {}\n"), ["cfg-off@1"]);
}

#[test]
fn environment_reads_by_path_or_macro() {
    let text = "fn a() {\n    std::env::var(\"A\");\n    env::var(\"B\");\n    env::var_os(\"C\");\n\
                let d = env!(\"D\");\n    let e = option_env!(\"E\", \"msg\");\n    ::std::env::var(\"F\");\n}\n";
    assert_eq!(reads(text), ["A", "B", "C", "D", "E", "F"]);
}

#[test]
fn what_only_looks_like_a_read_is_not_one() {
    let text = "fn a(name: &str) {\n    var(\"A\");\n    env::var(name);\n    std::env::args();\n\
                config::var(\"B\");\n    let s = \"env::var(\\\"C\\\")\";\n    // env!(\"D\")\n    format!(\"E\");\n}\n";
    assert!(reads(text).is_empty(), "{:?}", reads(text));
}

#[test]
fn a_read_with_a_literal_fallback_is_a_default() {
    let text = "fn a() {\n    env::var(\"A\").unwrap_or(\"a\".into());\n\
                env::var(\"B\").unwrap_or_else(|_| \"b\".into());\n\
                env::var(\"C\").as_deref().unwrap_or(\"c\");\n\
                env::var(\"D\").ok().unwrap_or_else(|| String::from(\"d\"));\n\
                option_env!(\"E\").unwrap_or(\"e\");\n\
                std::env::var(\"F\").unwrap_or_else(|_| r#\"f\"#.to_owned());\n}\n";
    let want = [("A", "a"), ("B", "b"), ("C", "c"), ("D", "d"), ("E", "e"), ("F", "f")];
    assert_eq!(defaults(text), want.map(|(n, v)| (n.to_owned(), v.to_owned())));
}

#[test]
fn a_fallback_that_is_not_a_literal_is_not_a_default() {
    let text = "fn a(v: String) {\n    env::var(\"A\").unwrap_or_default();\n    env::var(\"B\").unwrap_or(v);\n\
                env::var(\"C\").unwrap_or_else(|_| compute());\n    env::var(\"D\").map(|s| s).unwrap_or(\"d\".into());\n\
                other(\"E\").unwrap_or(\"e\");\n    env::var(\"F\").unwrap();\n}\n";
    assert!(defaults(text).is_empty(), "{:?}", defaults(text));
}

#[test]
fn a_literal_is_what_lies_between_its_quotes() {
    let text = "const A: &str = \"a\\\"b\";\nconst B: &str = r\"c\";\nconst C: &str = r##\"d\"#e\"##;\n\
                const D: &[u8] = b\"f\";\nconst E: &[u8] = br#\"g\"#;\nconst F: &str = \"\";\nconst G: char = 'h';\n\
                /// \"doc\"\nfn x() { println!(\"i {}\", 1); }\n";
    let tree = tree(text);
    let got: Vec<&str> = literals(cap(), &tree, text).into_iter().map(|(a, b)| &text[a..b]).collect();
    assert_eq!(got, ["a\\\"b", "c", "d\"#e", "f", "g", "", "i {}"]);
}

#[test]
fn assignments_name_their_target() {
    let text = "const TOKEN: &str = \"a\";\nstatic KEY: &str = \"b\";\nfn f(&mut self) {\n    let mut secret = \"c\";\n\
                self.password = \"d\";\n    let p = P { api_key: \"e\", ..Default::default() };\n}\n";
    assert_eq!(
        pairs(text, cap().assignment),
        [
            "TOKEN \"a\"",
            "KEY \"b\"",
            "secret \"c\"",
            "password \"d\"",
            "p P { api_key: \"e\", ..Default::default() }",
            "api_key \"e\""
        ]
    );
}

#[test]
fn comparisons_are_equality_only() {
    let text = "fn f() {\n    if env == \"production\" {}\n    if mode != \"dev\" {}\n    if n < 3 {}\n    let b = x && y;\n}\n";
    assert_eq!(pairs(text, cap().comparison), ["env \"production\"", "mode \"dev\""]);
}

#[test]
fn test_code_assigns_and_compares_nothing() {
    // Inline tests are the file's tests: `config-in-code` exempts their fixtures.
    let text = "#[cfg(test)]\nmod tests {\n    const TOKEN: &str = \"abcd\";\n    #[test]\n    fn a() { if env == \"prod\" {} }\n}\n\
                #[test]\nfn b() { let token = \"x\"; }\n";
    assert!(pairs(text, cap().assignment).is_empty());
    assert!(pairs(text, cap().comparison).is_empty());
    let module = "#![cfg(test)]\nconst TOKEN: &str = \"abcd\";\n";
    assert!(pairs(module, cap().assignment).is_empty());
}

#[test]
fn each_way_rust_drops_an_error_is_swallowed() {
    let text = "fn f() {\n    let _ = std::fs::remove_file(p);\n    let _ = tx.send(v).await;\n    w.flush().ok();\n\
                if let Err(_) = g() {}\n    match r {\n        Ok(v) => use_it(v),\n        Err(_) => {}\n    }\n\
                match s { Result::Err(e) => (), _ => () }\n}\n";
    assert_eq!(
        handled(text),
        [
            "swallowed@2 let _ = std::fs::remove_file(p);",
            "swallowed@3 let _ = tx.send(v).await;",
            "swallowed@4 w.flush().ok();",
            "swallowed@5 if let Err(_) = g() {}",
            "swallowed@8 Err(_) => {}",
            "swallowed@10 Result::Err(e) => ()",
        ]
    );
    assert!(handlers(text).iter().all(|h| h.level == crate::lang::text::Level::Medium));
}

#[test]
fn a_kept_handed_on_or_handled_error_is_not_swallowed() {
    let text = "fn f() -> Option<u8> {\n    let _guard = lock();\n    let _ = g()?;\n    let _ = write!(s, \"x\");\n\
                let v = x.ok();\n    if let Err(e) = g() { log(e); }\n    if let Ok(v) = g() { use_it(v); }\n\
                if let Err(_) = g() {} else { h(); }\n    match r { Err(_) => None, Ok(v) => Some(v) }\n\
                match r { Err(_) => continue, Ok(_) => {} }\n    let s = \"let _ = f(); x.ok();\";\n    y.ok()\n}\n";
    assert!(handled(text).is_empty(), "{:?}", handled(text));
}

#[test]
fn catch_unwind_is_the_broad_catch_keyed_by_the_call() {
    let text =
        "fn f() {\n    let r = std::panic::catch_unwind(|| run());\n    panic::catch_unwind(AssertUnwindSafe(g));\n}\n";
    assert_eq!(handled(text), ["broad@2 std::panic::catch_unwind", "broad@3 panic::catch_unwind"]);
}

#[test]
fn a_handler_in_test_code_is_the_test_s() {
    let text = "#[cfg(test)]\nmod tests {\n    fn helper() { let _ = std::fs::remove_dir_all(p); }\n}\n\
                #[tokio::test]\nasync fn a() { x.ok(); }\n";
    assert!(handled(text).is_empty(), "{:?}", handled(text));
}

#[test]
fn a_reason_above_or_inside_is_within_the_why() {
    let text = "fn f() {\n    // best effort: the file may be gone\n    let _ = std::fs::remove_file(p);\n\
                match r {\n        Err(_) => {\n            // retried by the caller\n        }\n        Ok(_) => {}\n    }\n\
                // far away\n\n    let _ = g();\n}\n";
    let got = handlers(text);
    let covers = |h: &Handler, needle: &str| {
        let at = text.find(needle).unwrap();
        h.why.0 <= at && at < h.why.1
    };
    assert!(covers(&got[0], "// best effort"));
    assert!(covers(&got[1], "// retried"));
    assert!(!covers(&got[2], "// far away"), "a comment a blank line above is not on the handler");
}
