//! TypeScript's `paths` and `baseUrl` (#66): an alias is an edge, a miss
//! through one is unresolved, and a package that only looks like one is
//! still a package.
use super::tests::{Tree, draw, modified, owned, paths, settings, tree};
use super::*;

/// Two modules of a monorepo, each mapping `@/*` to its own `src/`: one
/// through what its `tsconfig.json` extends, one with `baseUrl`.
fn monorepo() -> Tree {
    tree(&[
        ("package.json", r#"{ "name": "root", "private": true }"#),
        (
            "apps/web/tsconfig.json",
            "{\n  // the paths live in a shared file\n  \"extends\": \"./config/paths.json\",\n}\n",
        ),
        (
            "apps/web/config/paths.json",
            r#"{ "compilerOptions": { "paths": {
                "@/*": ["../src/*"],
                "env": ["../src/env/index.ts"],
                "~/*": ["../src/generated/*", "../src/*"],
            } } }"#,
        ),
        ("apps/web/src/lib/money.ts", "export const add = (a: number, b: number) => a + b;\n"),
        ("apps/web/src/env/index.ts", "export const env = {};\n"),
        ("apps/web/src/rates.ts", "export const rates = [];\n"),
        (
            "apps/web/src/cart.ts",
            "import { add } from \"@/lib/money\";\nimport { env } from \"env\";\nimport { rates } from \"~/rates\";\nimport x from \"@scope/pkg\";\nimport React from \"react\";\nimport gone from \"@/lib/gone\";\nexport const cart = add;\n",
        ),
        ("apps/web/test/cart.test.ts", "import { cart } from \"@/cart\";\n"),
        ("apps/admin/jsconfig.json", r#"{ "compilerOptions": { "baseUrl": "src", "paths": { "@/*": ["./*"] } } }"#),
        ("apps/admin/src/lib/money.js", "export const add = (a, b) => a + b;\n"),
        ("apps/admin/src/lib/tax.js", "export const tax = 0;\n"),
        (
            "apps/admin/src/report.js",
            "import { add } from \"@/lib/money\";\nimport { tax } from \"lib/tax\";\nimport nope from \"lib/nope\";\nimport _ from \"lodash\";\n",
        ),
        ("apps/admin/test/report.test.js", "import \"../src/report\";\n"),
        // Outside both modules: `@/lib/money` is no alias here.
        ("tools/stray.ts", "import { add } from \"@/lib/money\";\n"),
    ])
}

fn affected(m: &Impact) -> Vec<&str> {
    m.tests.iter().map(|t| t.file.as_str()).collect()
}

#[test]
fn an_alias_resolves_through_the_nearest_config_of_the_importing_file() {
    let t = monorepo();
    let m = draw(&t, &modified(&["apps/web/src/lib/money.ts"]), &settings(Vec::new()));
    assert_eq!(
        paths(&m),
        [(
            "apps/web/test/cart.test.ts".to_owned(),
            vec![owned(&["apps/web/test/cart.test.ts", "apps/web/src/cart.ts", "apps/web/src/lib/money.ts"])]
        )]
    );
    assert!(m.unreached.is_empty());
    // The same alias in the other module names the other module's file.
    let m = draw(&t, &modified(&["apps/admin/src/lib/money.js"]), &settings(Vec::new()));
    assert_eq!(affected(&m), ["apps/admin/test/report.test.js"]);
}

#[test]
fn an_exact_key_and_the_first_target_that_is_a_file_resolve() {
    let t = monorepo();
    let m = draw(&t, &modified(&["apps/web/src/env/index.ts", "apps/web/src/rates.ts"]), &settings(Vec::new()));
    assert_eq!(affected(&m), ["apps/web/test/cart.test.ts"]);
    assert!(m.unreached.is_empty(), "{:?}", m.unreached);
}

#[test]
fn base_url_alone_roots_a_bare_import_and_a_miss_under_one_of_its_folders_is_unresolved() {
    let t = monorepo();
    let m = draw(&t, &modified(&["apps/admin/src/lib/tax.js"]), &settings(Vec::new()));
    assert_eq!(affected(&m), ["apps/admin/test/report.test.js"]);
    let admin: Vec<(&str, usize)> =
        m.unresolved.iter().filter(|u| u.file.starts_with("apps/admin")).map(|u| (u.target.as_str(), u.line)).collect();
    assert_eq!(admin, [("lib/nope", 3)], "`lodash` is no folder under the base: a package");
}

#[test]
fn a_miss_through_an_alias_is_unresolved_and_a_package_that_looks_like_one_is_not() {
    let t = monorepo();
    let m = draw(&t, &modified(&["apps/web/src/lib/money.ts"]), &settings(Vec::new()));
    let unresolved: Vec<(&str, usize, &str)> =
        m.unresolved.iter().map(|u| (u.file.as_str(), u.line, u.target.as_str())).collect();
    // Not `@scope/pkg`, `react` or `lodash`, and not the stray file's
    // `@/lib/money`: no config governs it.
    assert_eq!(unresolved, [("apps/admin/src/report.js", 3, "lib/nope"), ("apps/web/src/cart.ts", 6, "@/lib/gone")]);
}

#[test]
fn the_nearest_false_positive_a_catch_all_key_or_one_into_node_modules_leaves_packages_alone() {
    let t = tree(&[
        (
            "web/tsconfig.json",
            r#"{ "compilerOptions": { "paths": { "*": ["./types/*"], "react": ["./node_modules/@types/react"], "@app/*": ["./src/*"] } } }"#,
        ),
        ("web/types/lodash.d.ts", "export {};\n"),
        ("web/src/a.ts", "export const a = 1;\n"),
        (
            "web/src/page.ts",
            "import _ from \"lodash\";\nimport fp from \"lodash/fp\";\nimport React from \"react\";\nimport { a } from \"@app/a\";\nimport { b } from \"@app-ui/b\";\n",
        ),
        ("web/test/page.test.ts", "import \"../src/page\";\n"),
    ]);
    let m = draw(&t, &modified(&["web/src/a.ts"]), &settings(Vec::new()));
    assert!(m.unresolved.is_empty(), "{:?}", m.unresolved);
    assert_eq!(affected(&m), ["web/test/page.test.ts"]);
}

#[test]
fn the_same_trees_give_the_same_map() {
    let t = monorepo();
    let changed = modified(&["apps/web/src/lib/money.ts", "apps/admin/src/lib/money.js"]);
    let first = draw(&t, &changed, &settings(Vec::new()));
    for _ in 0..5 {
        assert_eq!(draw(&monorepo(), &changed, &settings(Vec::new())), first);
    }
}
