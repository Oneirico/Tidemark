use std::time::Duration;

use crate::lang::modules::{Binds, imports_of, strings_of};
use crate::lang::{RUST, compile, parse};

fn imports(text: &str) -> Vec<(String, usize, Binds)> {
    let parsed = parse(&RUST, "src/a.rs", text, Duration::from_secs(5));
    assert!(parsed.issues.is_empty(), "{:?}", parsed.issues);
    imports_of(&RUST, "src/a.rs", parsed.tree.as_ref().unwrap(), text)
        .into_iter()
        .map(|i| (i.target, i.line + 1, i.binds))
        .collect()
}

fn targets(text: &str) -> Vec<String> {
    imports(text).into_iter().map(|(t, _, _)| t).collect()
}

fn relative(target: &str, from: &str) -> Option<String> {
    (RUST.caps.modules.unwrap().relative)(target, from)
}

#[test]
fn every_query_compiles_on_the_rust_grammar() {
    let cap = RUST.caps.modules.unwrap();
    assert_eq!(compile(&RUST, "a.rs", cap.query), Ok(()));
    assert_eq!(compile(&RUST, "a.rs", cap.strings), Ok(()));
}

#[test]
fn groups_aliases_globs_and_self_are_expanded() {
    let text = "use crate::{a::b, c};\nuse super::x as y;\nuse a::*;\nuse a::{self, b};\nuse std::{io::{self, Read}, fs::*, collections::HashMap as Map};\nuse ::std::fmt;\nextern crate serde_json;\nextern crate alloc as core2;\n";
    assert_eq!(
        targets(text),
        vec![
            "crate::a::b",
            "crate::c",
            "super::x",
            "a",
            "a",
            "a::b",
            "std::io",
            "std::io::Read",
            "std::fs",
            "std::collections::HashMap",
            "std::fmt",
            "serde_json",
            "alloc",
        ]
    );
}

#[test]
fn a_multi_line_group_puts_each_import_on_its_own_line() {
    let text = "use crate::{\n    engine::run,\n    report,\n};\n";
    assert_eq!(
        imports(text),
        vec![("crate::engine::run".into(), 2, Binds::Load), ("crate::report".into(), 3, Binds::Load)]
    );
}

#[test]
fn a_full_path_in_code_is_an_import_once_per_file() {
    let text = "fn f() {\n    crate::engine::glob::matches_any(x);\n    std::process::Command::new(\"git\");\n    crate::engine::glob::matches_any(y);\n    let s: crate::model::Store = todo();\n}\nimpl crate::report::Render for X {}\n";
    assert_eq!(
        imports(text),
        vec![
            ("crate::engine::glob::matches_any".into(), 2, Binds::Load),
            ("std::process::Command::new".into(), 3, Binds::Load),
            ("crate::model::Store".into(), 5, Binds::Load),
            ("crate::report::Render".into(), 7, Binds::Load),
        ]
    );
}

#[test]
fn a_path_already_named_by_a_use_is_not_counted_again() {
    let text = "use crate::a::f;\nfn g() { crate::a::f(); crate::a::f::<u8>(); }\n";
    assert_eq!(targets(text), vec!["crate::a::f"]);
}

#[test]
fn a_path_in_a_comment_or_string_before_does_not_hide_the_one_in_code() {
    let text = "// crate::a::f\nconst S: &str = \"crate::a::f\";\nfn g() { crate::a::f::g(); crate::a::f(); }\n";
    assert_eq!(targets(text), vec!["crate::a::f::g", "crate::a::f"]);
}

#[test]
fn a_path_inside_a_macro_is_an_import() {
    let text = "fn f() {\n    assert_eq!(crate::a::b(1), x::y);\n    println!(\"{}\", ::std::env::args().count());\n    v.collect::<Vec<_>>();\n}\n";
    assert_eq!(targets(text), vec!["crate::a::b", "x::y", "std::env::args"]);
}

// The nearest false positives: names a path, but not a module.
#[test]
fn types_primitives_visibility_attributes_and_mod_are_not_imports() {
    let text = "mod a;\npub(in crate::lang) mod b;\n#[allow(clippy::unwrap_used)]\n#[rustfmt::skip]\nfn f() -> Severity {\n    let n = u32::try_from(1);\n    let v = Vec::<u8>::new();\n    Self::g();\n    Severity::High\n}\n";
    assert_eq!(targets(text), Vec::<String>::new());
}

#[test]
fn an_attribute_from_a_crate_is_an_import() {
    assert_eq!(targets("#[tokio::main]\nasync fn main() {}\n"), vec!["tokio::main"]);
}

#[test]
fn an_import_in_a_comment_a_doc_comment_or_a_string_is_not_an_import() {
    let text = "// use crate::a;\n/* use crate::b; */\n/// use crate::c;\n//! crate::d::e()\nconst S: &str = \"use crate::f; crate::g::h()\";\nconst R: &str = r#\"std::process::Command\"#;\n";
    assert_eq!(targets(text), Vec::<String>::new());
}

#[test]
fn a_use_under_cfg_test_is_deferred() {
    let text = "use crate::a;\n#[cfg(test)]\nuse crate::b;\n#[cfg(test)]\nmod tests {\n    use super::*;\n    fn t() { crate::c::d(); }\n}\nmod m {\n    #![cfg(test)]\n    use crate::e;\n}\n#[cfg(not(test))]\nuse crate::f;\n";
    assert_eq!(
        imports(text),
        vec![
            ("crate::a".into(), 1, Binds::Load),
            ("crate::b".into(), 3, Binds::Deferred),
            ("super".into(), 6, Binds::Deferred),
            ("crate::c::d".into(), 7, Binds::Deferred),
            ("crate::e".into(), 11, Binds::Deferred),
            ("crate::f".into(), 14, Binds::Load),
        ]
    );
}

#[test]
fn crate_self_and_super_resolve_under_the_nearest_src() {
    assert_eq!(relative("crate::engine::glob", "rust/src/checks/layers.rs").as_deref(), Some("rust/src/engine/glob"));
    assert_eq!(relative("super::fields", "rust/src/checks/layers.rs").as_deref(), Some("rust/src/checks/fields"));
    assert_eq!(relative("super::x", "rust/src/checks/mod.rs").as_deref(), Some("rust/src/x"));
    assert_eq!(relative("self::x", "rust/src/checks/mod.rs").as_deref(), Some("rust/src/checks/x"));
    assert_eq!(relative("self::x", "rust/src/lib.rs").as_deref(), Some("rust/src/x"));
    assert_eq!(relative("super", "rust/src/checks/layers/tests.rs").as_deref(), Some("rust/src/checks/layers"));
    assert_eq!(relative("super::super::a", "src/x/y/z.rs").as_deref(), Some("src/x/a"));
    assert_eq!(relative("crate::a", "build.rs"), None);
    assert_eq!(relative("std::process", "src/a.rs"), None);
    assert_eq!(relative("serde_json", "src/a.rs"), None);
    let ids = RUST.caps.modules.unwrap().module_id.unwrap();
    assert_eq!(ids("rust/src/checks/mod.rs"), "rust/src/checks");
    assert_eq!(ids("rust/src/lib.rs"), "rust/src");
    assert_eq!(ids("rust/src/checks/layers.rs"), "rust/src/checks/layers");
}

#[test]
fn string_contents_are_found_and_char_literals_are_not() {
    let text = "const A: &str = \"x\\ny\";\nconst B: &str = r#\"z\"#;\nconst C: char = '(';\n";
    let parsed = parse(&RUST, "a.rs", text, Duration::from_secs(5));
    let spans = strings_of(&RUST, "a.rs", parsed.tree.as_ref().unwrap(), text);
    let found: Vec<&str> = spans.iter().map(|s| &text[s.start_byte..s.end_byte]).collect();
    assert_eq!(found, vec!["x", "\\n", "y", "z"]);
}
