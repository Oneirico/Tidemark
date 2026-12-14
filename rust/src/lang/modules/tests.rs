use std::time::Duration;

use super::*;
use crate::lang::{compile, pack_of, packs, parse};

fn imports(path: &str, text: &str) -> Vec<(String, usize, Binds)> {
    let pack = pack_of(path).unwrap();
    let parsed = parse(pack, path, text, Duration::from_secs(5));
    assert!(parsed.issues.is_empty(), "{path}: {:?}", parsed.issues);
    imports_of(pack, path, parsed.tree.as_ref().unwrap(), text)
        .into_iter()
        .map(|i| (i.target, i.line + 1, i.binds))
        .collect()
}

fn targets(path: &str, text: &str) -> Vec<String> {
    imports(path, text).into_iter().map(|(t, _, _)| t).collect()
}

fn i(target: &str, line: usize, binds: Binds) -> (String, usize, Binds) {
    (target.to_owned(), line, binds)
}

fn cap(path: &str) -> &'static Modules {
    pack_of(path).unwrap().caps.modules.unwrap()
}

#[test]
fn every_query_compiles_on_every_grammar_of_its_pack() {
    for pack in packs() {
        let Some(m) = pack.caps.modules else { continue };
        for ext in pack.extensions {
            let path = format!("a{ext}");
            assert_eq!(compile(pack, &path, m.query), Ok(()), "imports");
            assert_eq!(compile(pack, &path, m.strings), Ok(()), "strings");
        }
    }
}

#[test]
fn javascript_reads_every_form_of_import_and_how_it_binds() {
    let text = "import a from './a';\nimport './side';\nexport * from \"./b\";\nexport { x } from './c';\nconst r = require('./d');\nconst l = () => import('./e');\nfunction f() { return require('./g'); }\nimport {\n  h,\n} from '@scope/h';\n";
    assert_eq!(
        imports("a.js", text),
        vec![
            i("./a", 1, Binds::Load),
            i("./side", 2, Binds::Load),
            i("./b", 3, Binds::Load),
            i("./c", 4, Binds::Load),
            i("./d", 5, Binds::Load),
            i("./e", 6, Binds::Deferred),
            i("./g", 7, Binds::Deferred),
            i("@scope/h", 8, Binds::Load),
        ]
    );
}

#[test]
fn typescript_type_only_imports_are_erased_and_import_require_is_read() {
    let text = "import type { A } from './a';\nimport { type B } from './b';\nexport type { C } from './c';\nimport x = require('./x');\nconst l = import('./e');\n";
    let want = vec![
        i("./a", 1, Binds::Erased),
        i("./b", 2, Binds::Load),
        i("./c", 3, Binds::Erased),
        i("./x", 4, Binds::Load),
        i("./e", 5, Binds::Deferred),
    ];
    assert_eq!(imports("a.ts", text), want);
    assert_eq!(imports("a.tsx", text), want);
}

#[test]
fn an_import_in_a_comment_or_a_string_is_not_an_import() {
    let js = "// import a from './a';\n/* require('./b') */\nconst s = \"import c from './c'\";\nconst t = `require('./d')`;\n";
    assert_eq!(targets("a.ts", js), Vec::<String>::new());
    let py = "# import a\ns = \"from b import c\"\n\"\"\"\nimport d\n\"\"\"\n";
    assert_eq!(targets("a.py", py), Vec::<String>::new());
    assert_eq!(targets("a.jl", "# using A\ns = \"import B\"\n"), Vec::<String>::new());
    assert_eq!(targets("a.sh", "# source ./a.sh\necho \"source ./b.sh\"\n"), Vec::<String>::new());
}

#[test]
fn python_reads_absolute_relative_and_aliased_imports() {
    let text = "import a, b.c as d\nfrom . import x\nfrom ..db import s\nfrom .a.b import (y, z)\nfrom __future__ import annotations\n";
    assert_eq!(targets("a.py", text), vec!["a", "b.c", ".", "..db", ".a.b"]);
}

#[test]
fn python_imports_in_a_function_or_under_type_checking_are_deferred() {
    let text = "import a\ntry:\n    import b\nexcept ImportError:\n    pass\nif TYPE_CHECKING:\n    import c\ndef f():\n    import d\nclass K:\n    import e\n";
    assert_eq!(
        imports("a.py", text),
        vec![
            i("a", 1, Binds::Load),
            // Indented, so not static to the line scanner; but a `try` at
            // module level runs when the module loads, and so does a class body.
            i("b", 3, Binds::Load),
            i("c", 7, Binds::Deferred),
            i("d", 9, Binds::Deferred),
            i("e", 11, Binds::Load),
        ]
    );
}

#[test]
fn python_local_imports_are_those_in_a_function_outside_its_guards() {
    let text = "import a\ndef f():\n    import b\n    if TYPE_CHECKING:\n        import c\nclass K:\n    def m(self):\n        import d\nif __name__ == \"__main__\":\n    import e\n";
    let parsed = parse(pack_of("a.py").unwrap(), "a.py", text, Duration::from_secs(5));
    let local = local_imports_of(pack_of("a.py").unwrap(), "a.py", parsed.tree.as_ref().unwrap(), text);
    let found: Vec<(String, usize)> = local.into_iter().map(|i| (i.target, i.line + 1)).collect();
    assert_eq!(found, vec![("b".to_owned(), 3), ("d".to_owned(), 8)]);
}

#[test]
fn julia_reads_every_module_a_using_names_and_each_include() {
    let text =
        "using A\nusing B.C, D\nimport E: f, g\nusing .F\nimport ..G.H\nimport I as J\ninclude(\"x.jl\")\nf(include)\n";
    assert_eq!(targets("a.jl", text), vec!["A", "B.C", "D", "E", ".F", "..G.H", "I", "x.jl"]);
}

#[test]
fn bash_reads_the_first_argument_of_source_and_dot() {
    let text = "source ./lib.sh\n. \"$DIR/x.sh\"\nsource 'y.sh' arg\necho source z.sh\n";
    assert_eq!(targets("a.sh", text), vec!["./lib.sh", "$DIR/x.sh", "y.sh"]);
}

#[test]
fn a_relative_target_resolves_to_a_repository_path() {
    let js = cap("a.ts");
    assert_eq!((js.relative)("../db", "src/routes/a.ts").as_deref(), Some("src/db"));
    assert_eq!((js.relative)("./x/index.js", "src/a.ts").as_deref(), Some("src/x"));
    assert_eq!((js.relative)("../../up", "a.ts").as_deref(), Some("../../up"));
    assert_eq!((js.relative)("@prisma/client", "src/a.ts"), None);
    assert_eq!((js.module_id.unwrap())("src/a/index.tsx"), "src/a");

    let py = cap("a.py");
    assert_eq!((py.relative)("..db", "app/routes/c.py").as_deref(), Some("app/db"));
    assert_eq!((py.relative)(".a.b", "pkg/m.py").as_deref(), Some("pkg/a/b"));
    assert_eq!((py.relative)(".", "pkg/m.py").as_deref(), Some("pkg"));
    assert_eq!((py.relative)("pkg.b", "pkg/m.py"), None);
    assert_eq!((py.rooted)("pkg.b").as_deref(), Some("pkg/b"));
    assert_eq!((py.module_id.unwrap())("src/pkg/__init__.py"), "src/pkg");

    let jl = cap("a.jl");
    assert_eq!((jl.relative)("sub/x.jl", "src/A.jl").as_deref(), Some("src/sub/x"));
    assert_eq!((jl.relative)(".F", "src/A.jl"), None);
    assert_eq!((jl.module_id.unwrap())("src/A.jl"), "src/A");

    let sh = cap("a.sh");
    assert_eq!((sh.relative)("./lib.sh", "bin/run.sh").as_deref(), Some("bin/lib"));
    assert_eq!((sh.relative)("lib/x.bash", "bin/run.sh").as_deref(), Some("bin/lib/x"));
    assert_eq!((sh.relative)("$(dirname $0)/lib.sh", "bin/run.sh").as_deref(), Some("bin/lib"));
    assert_eq!((sh.relative)("${BASH_SOURCE%/*}/../lib.sh", "bin/run.sh").as_deref(), Some("lib"));
    assert_eq!((sh.relative)("$BATS_TEST_DIRNAME/helper.bash", "test/a.bats").as_deref(), Some("test/helper"));
    // Built when the script runs: a pattern, never a guess.
    assert_eq!((sh.relative)("$DIR/lib.sh", "bin/run.sh").as_deref(), Some("**/lib"));
    assert_eq!((sh.relative)("${ROOT}/lib/$(name).sh", "bin/run.sh").as_deref(), Some("**/lib/**"));
    assert_eq!((sh.relative)("/etc/profile", "bin/run.sh"), None);
    assert_eq!((sh.relative)("~/.bashrc", "bin/run.sh"), None);
}

#[test]
fn string_contents_are_found_but_not_template_substitutions() {
    let text = "const t = `a${fetch(x)}b`;\nconst s = 'fetch(';\nconst re = /fetch\\(/;\n";
    let pack = pack_of("a.js").unwrap();
    let parsed = parse(pack, "a.js", text, Duration::from_secs(5));
    let spans = strings_of(pack, "a.js", parsed.tree.as_ref().unwrap(), text);
    let found: Vec<&str> = spans.iter().map(|s| &text[s.start_byte..s.end_byte]).collect();
    assert_eq!(found, vec!["a", "b", "fetch(", "fetch\\("]);
}

#[test]
fn a_heredoc_is_text_but_its_expansions_are_code() {
    let text = "cat <<EOF\nfetch( $(fetch x) ${y} z\nEOF\ncat <<'E'\nplain\nE\n";
    let pack = pack_of("a.sh").unwrap();
    let parsed = parse(pack, "a.sh", text, Duration::from_secs(5));
    let spans = strings_of(pack, "a.sh", parsed.tree.as_ref().unwrap(), text);
    let found: Vec<&str> = spans.iter().map(|s| &text[s.start_byte..s.end_byte]).collect();
    assert_eq!(found, vec!["fetch( ", " ", " z\n", "plain\n"]);
}

#[test]
fn join_folds_dots_and_keeps_what_climbs_above_the_root() {
    assert_eq!(join("a/b", "../c"), "a/c");
    assert_eq!(join("", "./c"), "c");
    assert_eq!(join("a", "../../c"), "../c");
    assert_eq!(join("", ""), ".");
    assert_eq!(dirname("a/b.ts"), "a");
    assert_eq!(dirname("b.ts"), "");
}
