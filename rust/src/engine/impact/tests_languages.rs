//! Edges for Rust, Go, Julia and Bash (#94): from what each writes literally, with
//! no build system run. Each: a change to a leaf file maps to the test that
//! reaches it, and the nearest case that must not.
use super::tests::{draw, modified, owned, paths, settings, tree};

#[test]
fn rust_a_leaf_reaches_its_unit_tests_through_mod_and_use_super_and_crate_paths() {
    let t = tree(&[
        (
            "app/src/lib.rs",
            "pub mod engine;\n#[path = \"gen/out.rs\"]\nmod generated;\nmod absent;\n#[cfg(test)]\nmod tests;\n",
        ),
        ("app/src/tests.rs", "use super::*;\n#[test]\nfn t() {}\n"),
        ("app/src/engine.rs", "mod glob;\npub mod inline { pub mod deep; }\n#[cfg(test)]\nmod tests;\n"),
        ("app/src/engine/glob.rs", "pub fn matches() -> bool { true }\n"),
        ("app/src/engine/inline/deep.rs", "pub fn d() {}\n"),
        ("app/src/engine/tests.rs", "use super::*;\n#[test]\nfn t() { assert!(glob::matches()); }\n"),
        ("app/src/gen/out.rs", "pub fn g() {}\n"),
        ("app/src/report.rs", "use crate::engine::glob::matches;\npub fn r() -> bool { matches() }\n"),
        ("app/src/report/tests.rs", "use crate::report::r;\n#[test]\nfn t() { assert!(r()); }\n"),
    ]);
    let m = draw(&t, &modified(&["app/src/engine/glob.rs"]), &settings(Vec::new()));
    assert_eq!(
        paths(&m),
        [
            (
                "app/src/engine/tests.rs".to_owned(),
                vec![owned(&["app/src/engine/tests.rs", "app/src/engine.rs", "app/src/engine/glob.rs"])]
            ),
            // `crate::engine::glob::matches` names an item: it lands on its module.
            (
                "app/src/report/tests.rs".to_owned(),
                vec![owned(&["app/src/report/tests.rs", "app/src/report.rs", "app/src/engine/glob.rs"])]
            ),
            (
                "app/src/tests.rs".to_owned(),
                vec![owned(&["app/src/tests.rs", "app/src/lib.rs", "app/src/engine.rs", "app/src/engine/glob.rs"])]
            ),
        ]
    );
    for leaf in ["app/src/engine/inline/deep.rs", "app/src/gen/out.rs"] {
        let m = draw(&t, &modified(&[leaf]), &settings(Vec::new()));
        assert!(m.unreached.is_empty() && m.unmapped.is_empty(), "{leaf} is declared: {m:?}");
    }
    let found: Vec<(&str, &str)> = m.unresolved.iter().map(|u| (u.file.as_str(), u.target.as_str())).collect();
    assert_eq!(found, [("app/src/lib.rs", "app/src/absent")], "a `mod` with no file says so");
}

#[test]
fn rust_the_nearest_false_positive_a_sibling_no_mod_or_path_names_is_unreached() {
    let t = tree(&[
        ("src/lib.rs", "mod a;\n"),
        ("src/a.rs", "pub fn f() {}\n#[cfg(test)]\nmod tests;\n"),
        ("src/a/tests.rs", "use super::f;\n#[test]\nfn t() { f(); }\n"),
        // Not declared anywhere: not compiled, so no test reaches it.
        ("src/stray.rs", "pub fn s() {}\n"),
        // `std` and another crate are not the repository's.
        ("src/b.rs", "use std::fs;\nuse serde::Serialize;\n"),
    ]);
    let m = draw(&t, &modified(&["src/stray.rs", "src/b.rs"]), &settings(Vec::new()));
    assert!(m.tests.is_empty());
    assert_eq!(m.unreached, ["src/b.rs", "src/stray.rs"]);
    assert!(m.unresolved.is_empty(), "{:?}", m.unresolved);
}

#[test]
fn rust_a_module_and_its_child_that_use_each_other_are_no_cycle_where_the_change_map_follows_both() {
    use crate::checks::context::{Ctx, SourceFile};
    use crate::checks::finding::Scope;
    use crate::checks::{Check, Output, by_id};
    let files: Vec<SourceFile> = [("src/a.rs", "mod b;\npub use b::f;\n"), ("src/a/b.rs", "use super::G;\n")]
        .iter()
        .map(|(rel, text)| {
            let pack = crate::lang::pack_of(rel).unwrap();
            SourceFile::new(rel.into(), (*rel).to_owned(), pack, false, Scope::Runtime, (*text).to_owned())
        })
        .collect();
    let cycles: &dyn Check = by_id("cycles").unwrap();
    let ctx = Ctx::new(std::path::Path::new("."), &files);
    let found = cycles.run(&ctx, &serde_json::Map::new());
    assert!(!found.iter().any(|o| matches!(o, Output::Finding(_))), "a module and its child are one unit");
}

const GO_MOD: &str = "module example.com/app\n\ngo 1.22\n";

#[test]
fn go_a_leaf_reaches_the_tests_of_its_package_and_of_the_packages_that_import_it() {
    let t = tree(&[
        ("go.mod", GO_MOD),
        ("internal/db/db.go", "package db\n\nfunc Open() {}\n"),
        ("internal/db/conn.go", "package db\n\nfunc conn() {}\n"),
        ("internal/db/db_test.go", "package db\n\nimport \"testing\"\n\nfunc TestOpen(t *testing.T) { Open() }\n"),
        ("api/api.go", "package api\n\nimport \"example.com/app/internal/db\"\n\nfunc Serve() { db.Open() }\n"),
        (
            "api/api_test.go",
            "package api_test\n\nimport (\n\t\"testing\"\n\t\"example.com/app/api\"\n)\n\nfunc TestServe(t *testing.T) { api.Serve() }\n",
        ),
        (
            "cmd/odd.go",
            "package main\n\nimport (\n\t\"fmt\"\n\t\"github.com/spf13/cobra\"\n\t\"example.com/app/missing\"\n)\n",
        ),
    ]);
    let m = draw(&t, &modified(&["internal/db/conn.go"]), &settings(Vec::new()));
    assert_eq!(
        paths(&m),
        [
            ("api/api_test.go".to_owned(), vec![owned(&["api/api_test.go", "api/api.go", "internal/db/conn.go"])]),
            ("internal/db/db_test.go".to_owned(), vec![owned(&["internal/db/db_test.go", "internal/db/conn.go"])]),
        ]
    );
    let found: Vec<(&str, &str)> = m.unresolved.iter().map(|u| (u.file.as_str(), u.target.as_str())).collect();
    assert_eq!(found, [("cmd/odd.go", "example.com/app/missing")], "fmt and cobra are not the repository's");
}

#[test]
fn go_the_nearest_false_positive_another_module_of_a_like_path_is_not_followed() {
    let t = tree(&[
        ("go.mod", GO_MOD),
        ("util/util.go", "package util\n"),
        ("app_test.go", "package app\n\nimport \"example.com/application/util\"\n"),
    ]);
    let m = draw(&t, &modified(&["util/util.go"]), &settings(Vec::new()));
    assert!(m.tests.is_empty() && m.unresolved.is_empty(), "{m:?}");
    assert_eq!(m.unreached, ["util/util.go"]);
}

#[test]
fn julia_a_leaf_reaches_runtests_through_include_and_using_the_package() {
    let t = tree(&[
        ("Project.toml", "name = \"Pkg1\"\nuuid = \"0\"\n\n[deps]\nFlux = \"1\"\n"),
        ("src/Pkg1.jl", "module Pkg1\nusing Flux\ninclude(\"leaf.jl\")\nend\n"),
        ("src/leaf.jl", "f(x) = x\n"),
        ("src/stray.jl", "g(x) = x\n"),
        ("test/runtests.jl", "using Test\ninclude(\"core.jl\")\n"),
        ("test/core.jl", "using Pkg1\n@test Pkg1.f(1) == 1\n"),
    ]);
    let m = draw(&t, &modified(&["src/leaf.jl", "src/stray.jl"]), &settings(Vec::new()));
    assert_eq!(
        paths(&m),
        [(
            "test/runtests.jl".to_owned(),
            vec![owned(&["test/runtests.jl", "test/core.jl", "src/Pkg1.jl", "src/leaf.jl"])]
        )]
    );
    assert_eq!(m.unreached, ["src/stray.jl"], "a file nothing includes is reached by nothing");
    assert!(m.unresolved.is_empty(), "Test and Flux are not the repository's: {:?}", m.unresolved);
}

#[test]
fn bash_a_leaf_reaches_the_test_that_sources_it_by_a_literal_path_or_the_scripts_own_folder() {
    let t = tree(&[
        ("lib/util.sh", "say() { echo \"$1\"; }\n"),
        ("lib/main.sh", "source \"$(dirname \"${BASH_SOURCE[0]}\")/util.sh\"\n. ./more.sh\nsource /etc/profile\n"),
        ("lib/more.sh", "more() { :; }\n"),
        ("test/main_test.sh", ". \"${BASH_SOURCE%/*}/../lib/main.sh\"\nsource helpers/none.sh\n"),
    ]);
    let m = draw(&t, &modified(&["lib/util.sh", "lib/more.sh"]), &settings(Vec::new()));
    assert_eq!(
        paths(&m),
        [(
            "test/main_test.sh".to_owned(),
            vec![
                owned(&["test/main_test.sh", "lib/main.sh", "lib/more.sh"]),
                owned(&["test/main_test.sh", "lib/main.sh", "lib/util.sh"]),
            ]
        )]
    );
    let found: Vec<(&str, &str)> = m.unresolved.iter().map(|u| (u.file.as_str(), u.target.as_str())).collect();
    assert_eq!(found, [("test/main_test.sh", "helpers/none.sh")], "/etc/profile is not the repository's");
}

#[test]
fn bash_the_nearest_false_positive_a_path_built_from_a_variable_stays_unmapped_and_says_so() {
    let t = tree(&[
        ("scripts/run.sh", "DIR=\"$(pwd)/scripts\"\nsource \"$DIR/x.sh\"\n"),
        ("scripts/x.sh", "x() { :; }\n"),
        ("scripts/y.sh", "y() { :; }\n"),
        ("test/run_test.sh", "source ../scripts/run.sh\n"),
    ]);
    let m = draw(&t, &modified(&["scripts/x.sh", "scripts/y.sh"]), &settings(Vec::new()));
    assert!(m.tests.is_empty(), "no guess at which file $DIR names: {m:?}");
    assert_eq!(m.unmapped, ["scripts/x.sh"], "it may be any x.sh");
    assert_eq!(m.unreached, ["scripts/y.sh"], "and it cannot be y.sh");
    let found: Vec<(&str, &str)> = m.unresolved.iter().map(|u| (u.file.as_str(), u.target.as_str())).collect();
    assert_eq!(found, [("scripts/run.sh", "$DIR/x.sh")]);
}

#[test]
fn bats_a_leaf_reaches_the_bats_test_that_loads_or_sources_it_from_its_own_folder() {
    let t = tree(&[
        ("lib/util.sh", "say() { echo \"$1\"; }\n"),
        ("lib/main.sh", "run() { :; }\n"),
        ("test/helper.bash", "source \"$BATS_TEST_DIRNAME/../lib/util.sh\"\n"),
        (
            "test/app.bats",
            "setup() {\n  load helper\n  bats_load_library bats-support\n  load missing\n  source \"${BATS_TEST_DIRNAME}/../lib/main.sh\"\n}\n\n@test \"says\" {\n  run say hi\n}\n",
        ),
    ]);
    let m = draw(&t, &modified(&["lib/util.sh", "lib/main.sh"]), &settings(Vec::new()));
    assert_eq!(
        paths(&m),
        [(
            "test/app.bats".to_owned(),
            vec![
                owned(&["test/app.bats", "lib/main.sh"]),
                owned(&["test/app.bats", "test/helper.bash", "lib/util.sh"]),
            ]
        )]
    );
    // A library bats finds on its own path is not the repository's to hold.
    let found: Vec<(&str, &str)> = m.unresolved.iter().map(|u| (u.file.as_str(), u.target.as_str())).collect();
    assert_eq!(found, [("test/app.bats", "missing")]);
}

#[test]
fn a_component_carries_a_change_to_the_test_that_imports_it() {
    let t = tree(&[
        ("src/rate.ts", "export const rate = 1;\n"),
        (
            "src/Price.vue",
            "<script setup>\nimport { rate } from './rate'\n</script>\n<template>{{ rate }}</template>\n",
        ),
        ("src/Price.ts", "export const other = 1;\n"),
        ("test/price.test.ts", "import Price from '../src/Price.vue';\ntest('p', () => Price);\n"),
    ]);
    let m = draw(&t, &modified(&["src/rate.ts"]), &settings(Vec::new()));
    let way = vec![owned(&["test/price.test.ts", "src/Price.vue", "src/rate.ts"])];
    assert_eq!(paths(&m), [("test/price.test.ts".to_owned(), way)]);
    // The module beside it, of the same name, is another file.
    let m = draw(&t, &modified(&["src/Price.ts"]), &settings(Vec::new()));
    assert!(paths(&m).is_empty());
}
