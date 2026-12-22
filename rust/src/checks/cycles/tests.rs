use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::*;
use crate::checks::finding::Scope;
use crate::lang::pack_of;

fn file(rel: &str, text: &str) -> SourceFile {
    let is_test = rel.contains(".test.");
    SourceFile::new(PathBuf::from(rel), rel.to_owned(), pack_of(rel).unwrap(), is_test, Scope::Runtime, text.to_owned())
}

fn findings(settings: Value, files: &[(&str, &str)]) -> Vec<Finding> {
    let files: Vec<SourceFile> = files.iter().map(|(rel, text)| file(rel, text)).collect();
    let ctx = Ctx::new(Path::new("."), &files);
    let Value::Object(settings) = settings else { panic!("settings must be an object") };
    assert_eq!(Cycles.validate(&settings), Ok(()));
    Cycles
        .run(&ctx, &settings)
        .into_iter()
        .filter_map(|o| match o {
            Output::Finding(f) => Some(f),
            _ => None,
        })
        .collect()
}

fn keys(settings: Value, files: &[(&str, &str)]) -> Vec<String> {
    findings(settings, files).into_iter().map(|f| f.key).collect()
}

#[test]
fn a_three_file_loop_is_one_finding_type_only_and_lazy_imports_are_not_edges() {
    let files = [
        ("src/a.ts", "import { b } from \"./b\";\n"),
        ("src/b.ts", "import { c } from \"./c\";\n"),
        ("src/c.ts", "import { a } from \"./a\";\n"),
        ("src/d.ts", "import type { E } from \"./e\";\n"),
        ("src/e.ts", "import { d } from \"./d\";\nconst lazy = () => import(\"./f\");\n"),
        ("src/f.ts", "import { e } from \"./e\";\n"),
    ];
    let fs = findings(json!({}), &files);
    assert_eq!(fs.len(), 1);
    let f = &fs[0];
    assert_eq!(f.key, "src/a,src/b,src/c");
    assert_eq!((f.check.as_str(), f.rule.as_str(), f.severity, f.line), ("cycles", "cycle", Severity::Medium, 0));
    assert_eq!((f.file.as_str(), f.measure), ("src/a.ts", Some(3)));
    assert_eq!(f.message, "3 modules import each other in a loop: src/a, src/b, src/c");
}

#[test]
fn python_module_level_imports_form_edges_function_local_imports_break_the_cycle() {
    let files = [
        ("src/pkg/a.py", "from pkg.b import x\n"),
        ("src/pkg/b.py", "from .a import y\n"),
        ("src/pkg/c.py", "from pkg.d import z\n"),
        ("src/pkg/d.py", "def f():\n    from pkg.c import w\n"),
    ];
    assert_eq!(keys(json!({ "pythonRoots": ["src"] }), &files), vec!["src/pkg/a,src/pkg/b"]);
    // Without the root, `pkg.b` is a package outside the repository.
    assert!(keys(json!({}), &files).is_empty());
}

#[test]
fn python_type_checking_imports_break_the_cycle_and_init_is_its_package() {
    let files = [
        ("pkg/__init__.py", "from .a import x\n"),
        ("pkg/a.py", "from . import y\n"),
        ("pkg/b.py", "from typing import TYPE_CHECKING\nif TYPE_CHECKING:\n    from .c import z\n"),
        ("pkg/c.py", "from .b import w\n"),
    ];
    assert_eq!(keys(json!({}), &files), vec!["pkg,pkg/a"]);
}

#[test]
fn python_from_a_package_import_a_submodule_imports_the_submodule_not_the_init() {
    // #120: `from . import data` loads `pkg/data.py`; `pkg/__init__` binds nothing it needs.
    let files = [
        ("pkg/__init__.py", "from .server import serve\n"),
        ("pkg/server.py", "from . import data\nfrom pkg import data as d2\n"),
        ("pkg/data.py", "X = 1\n"),
    ];
    assert_eq!(keys(json!({ "pythonRoots": ["."] }), &files), Vec::<String>::new());
    // A name beside the submodule is the package's: the loop is back.
    let mixed = [files[0], ("pkg/server.py", "from . import data, serve_all\n"), files[2]];
    assert_eq!(keys(json!({}), &mixed), vec!["pkg,pkg/server"]);
}

#[test]
fn a_require_at_module_level_binds_at_load_one_in_a_function_does_not() {
    // The line scanner followed only `import`/`export` lines; a top-level
    // `require` binds when the module loads, so it is an edge too.
    let files = [
        ("a.js", "const b = require('./b');\n"),
        ("b.js", "const a = require('./a.js');\n"),
        ("c.js", "const d = require('./d');\n"),
        ("d.js", "function f() { return require('./c'); }\n"),
    ];
    assert_eq!(keys(json!({}), &files), vec!["a,b"]);
}

#[test]
fn an_index_file_is_its_directory_and_a_self_import_is_no_cycle() {
    let files = [
        ("src/x/index.ts", "export * from '../y';\nimport { me } from './index';\n"),
        ("src/y.ts", "import { x } from './x';\n"),
        ("src/z.ts", "import { z } from './z';\n"),
    ];
    let fs = findings(json!({}), &files);
    assert_eq!(fs.iter().map(|f| f.key.as_str()).collect::<Vec<_>>(), vec!["src/x,src/y"]);
    assert_eq!(fs[0].file, "src/x/index.ts");
}

#[test]
fn dir_level_folds_files_into_directories() {
    let files = [
        ("src/x/a.ts", "import { b } from '../y/b';\n"),
        ("src/y/b.ts", "import { c } from '../x/c';\n"),
        ("src/x/c.ts", "export const c = 1;\n"),
        ("src/z/p.ts", "import { q } from './q';\n"),
        ("src/z/q.ts", "import { p } from './p';\n"),
    ];
    assert_eq!(keys(json!({}), &files), vec!["src/z/p,src/z/q"]);
    let fs = findings(json!({ "level": "dir" }), &files);
    assert_eq!(fs.iter().map(|f| f.key.as_str()).collect::<Vec<_>>(), vec!["src/x,src/y"]);
    assert_eq!(fs[0].message, "2 directories import each other in a loop: src/x, src/y");
}

#[test]
fn separate_loops_are_separate_findings_tests_and_unfollowed_languages_are_not_nodes_and_a_julia_include_loop_is() {
    let files = [
        ("a.ts", "import './b';\n"),
        ("b.ts", "import './a';\n"),
        ("c.ts", "import './d';\n"),
        ("d.ts", "import './c';\n"),
        ("e.ts", "import './e.test';\n"),
        ("e.test.ts", "import './e';\n"),
        ("s/a.sh", "source ./b.sh\n"),
        ("s/b.sh", "source ./a.sh\n"),
        ("j/a.jl", "include(\"b.jl\")\n"),
        ("j/b.jl", "include(\"a.jl\")\n"),
    ];
    // Two files that include each other never finish loading.
    assert_eq!(keys(json!({}), &files), vec!["a,b", "c,d", "j/a,j/b"]);
}

#[test]
fn rust_siblings_that_use_each_other_are_a_cycle_landing_on_the_module_of_the_item() {
    let files = [
        ("rust/src/lib.rs", "mod engine;\nmod report;\n"),
        ("rust/src/engine/mod.rs", "mod run;\nmod config;\n"),
        ("rust/src/engine/run.rs", "use super::config::Config;\npub fn run() {}\n"),
        ("rust/src/engine/config.rs", "pub struct Config;\nfn f() { crate::engine::run::run() }\n"),
        ("rust/src/report.rs", "use crate::engine::run;\n"),
    ];
    let fs = findings(json!({}), &files);
    assert_eq!(
        fs.iter().map(|f| f.key.as_str()).collect::<Vec<_>>(),
        vec!["rust/src/engine/config,rust/src/engine/run"]
    );
    assert_eq!(fs[0].file, "rust/src/engine/config.rs");
}

#[test]
fn rust_a_module_and_one_nested_in_it_are_one_unit_and_test_only_imports_are_no_edge() {
    let files = [
        ("src/lib.rs", "mod engine;\npub use engine::run;\npub struct Root;\n"),
        ("src/engine/mod.rs", "mod run;\npub use self::run::run;\nuse crate::Root;\npub struct Ctx;\n"),
        ("src/engine/run.rs", "use super::*;\nuse super::super::Root;\npub fn run(_: Ctx) {}\n"),
        ("src/a.rs", "pub fn a() {}\n#[cfg(test)]\nmod tests {\n    use crate::b::b;\n}\n"),
        ("src/b.rs", "use crate::a::a;\npub fn b() { a() }\n"),
    ];
    assert_eq!(keys(json!({}), &files), Vec::<String>::new());
}

#[test]
fn tarjan_finds_a_loop_inside_a_larger_walk() {
    let mut g = Graph::new();
    for (v, ws) in [("a", vec!["b"]), ("b", vec!["c", "e"]), ("c", vec!["d"]), ("d", vec!["b"]), ("e", vec![])] {
        g.insert(v.to_owned(), ws.into_iter().map(str::to_owned).collect());
    }
    assert_eq!(strongly_connected(&g), vec![vec!["b".to_owned(), "c".to_owned(), "d".to_owned()]]);
}

#[test]
fn settings_are_refused_by_name() {
    let refused = |v: Value| {
        let Value::Object(s) = v else { panic!() };
        Cycles.validate(&s).unwrap_err()
    };
    assert_eq!(refused(json!({ "level": "module" })), "level: must be one of \"file\", \"dir\"");
    assert_eq!(refused(json!({ "pythonRoots": "src" })), "pythonRoots: must be an array of strings");
    assert_eq!(refused(json!({ "roots": [] })), "roots: unknown setting");
}
