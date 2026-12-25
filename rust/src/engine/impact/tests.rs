use std::collections::BTreeMap;
use std::path::PathBuf;

use super::*;
use crate::checks::finding::Scope;
use crate::engine::config::{DEFAULT_IMPACT_TESTS, ImpactRule};

/// The run's default `tests`, which hold folders: what `Support` means.
const RUN_TESTS: &[&str] = &["**/test/**", "**/tests/**", "conftest.py", "*.test.*", "test_*.py"];

pub(super) struct Tree {
    pub(super) files: Vec<SourceFile>,
    pub(super) tree: Vec<String>,
    pub(super) manifests: Vec<(String, String)>,
}

pub(super) fn tree(entries: &[(&str, &str)]) -> Tree {
    let run_tests: Vec<String> = RUN_TESTS.iter().map(|s| (*s).to_owned()).collect();
    let mut files = Vec::new();
    for (rel, text) in entries {
        if let Some(pack) = pack_of(rel) {
            let is_test = matches_any(rel, &run_tests);
            let f = SourceFile::new(
                PathBuf::from(rel),
                (*rel).to_owned(),
                pack,
                is_test,
                Scope::Runtime,
                (*text).to_owned(),
            );
            files.push(f);
        }
    }
    files.sort_by(|a, b| a.rel.cmp(&b.rel));
    let mut tree: Vec<String> = entries.iter().map(|(r, _)| (*r).to_owned()).collect();
    tree.sort();
    // As the CLI reads them: by name, then what an alias config extends.
    let text = |rel: &str| entries.iter().find(|(r, _)| *r == rel).map(|(_, t)| (*t).to_owned());
    let manifests = crate::lang::mounts::aliases::configs(&tree, &mut |rel| text(rel));
    Tree { files, tree, manifests }
}

pub(super) fn settings(rules: Vec<ImpactRule>) -> ImpactSettings {
    ImpactSettings {
        tests: DEFAULT_IMPACT_TESTS.iter().map(|s| (*s).to_owned()).collect(),
        roots: Vec::new(),
        rules,
        ..ImpactSettings::default()
    }
}

pub(super) fn draw(t: &Tree, changed: &[(&str, Status)], settings: &ImpactSettings) -> Impact {
    let changed: BTreeMap<String, Status> = changed.iter().map(|(r, s)| ((*r).to_owned(), *s)).collect();
    let support = owned(RUN_TESTS);
    let input = Input {
        files: &t.files,
        tree: &t.tree,
        manifests: &t.manifests,
        changed: &changed,
        support: &support,
        settings,
        workers: 2,
    };
    map(&input)
}

pub(super) fn modified(files: &[&'static str]) -> Vec<(&'static str, Status)> {
    files.iter().map(|f| (*f, Status::Modified)).collect()
}

/// Each affected test, with the path to each changed file it reaches.
pub(super) fn paths(m: &Impact) -> Vec<(String, Vec<Vec<String>>)> {
    m.tests.iter().map(|t| (t.file.clone(), t.reaches.iter().map(|r| r.path.clone()).collect())).collect()
}

pub(super) fn owned(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_owned()).collect()
}

const CORE: &str = r#"{
  "name": "@acme/core",
  "exports": {
    ".": { "types": "./dist/index.d.ts", "import": "./dist/index.js" },
    "./money": "./src/money.ts",
    "./util/*": "./src/util/*.ts",
    "./internal/*": null
  }
}"#;

pub(super) fn workspace() -> Tree {
    tree(&[
        ("package.json", r#"{ "name": "root", "private": true, "workspaces": ["packages/*", "apps/*"] }"#),
        ("packages/core/package.json", CORE),
        ("packages/core/src/index.ts", "export * from \"./money\";\n"),
        ("packages/core/src/money.ts", "export const add = (a: number, b: number) => a + b;\n"),
        ("packages/core/src/util/round.ts", "export const round = (x: number) => Math.round(x);\n"),
        ("packages/core/src/unused.ts", "export const nobody = 1;\n"),
        ("apps/web/package.json", r#"{ "name": "web", "dependencies": { "@acme/core": "workspace:*" } }"#),
        (
            "apps/web/src/cart.ts",
            "import { add } from \"@acme/core/money\";\nimport type { Money } from \"@acme/core\";\nimport { round } from \"@acme/core/util/round\";\nexport const cart = (a: number) => round(add(a, 1));\n",
        ),
        ("apps/web/src/lazy.ts", "export const later = () => import(\"@acme/core/money\");\n"),
        (
            "apps/web/src/broken.ts",
            "import a from \"@acme/core/nope\";\nimport b from \"./missing\";\nimport React from \"react\";\n",
        ),
        ("apps/web/test/cart.test.ts", "import { cart } from \"../src/cart\";\n"),
        ("apps/web/test/lazy.test.ts", "import { later } from \"../src/lazy\";\n"),
        ("apps/web/test/helpers/render.ts", "import { add } from \"@acme/core\";\nexport const render = add;\n"),
        ("apps/web/test/page.test.ts", "import { render } from \"./helpers/render\";\n"),
    ])
}

#[test]
fn a_workspace_package_resolves_through_its_exports_subpaths_patterns_and_built_entry() {
    let t = workspace();
    let m = draw(&t, &modified(&["packages/core/src/money.ts"]), &settings(Vec::new()));
    assert_eq!(
        paths(&m),
        vec![
            (
                "apps/web/test/cart.test.ts".to_owned(),
                vec![owned(&["apps/web/test/cart.test.ts", "apps/web/src/cart.ts", "packages/core/src/money.ts"])]
            ),
            (
                "apps/web/test/lazy.test.ts".to_owned(),
                vec![owned(&["apps/web/test/lazy.test.ts", "apps/web/src/lazy.ts", "packages/core/src/money.ts"])]
            ),
            // `.` names `./dist/index.js`; the tree holds its source under `src/`.
            (
                "apps/web/test/page.test.ts".to_owned(),
                vec![owned(&[
                    "apps/web/test/page.test.ts",
                    "apps/web/test/helpers/render.ts",
                    "packages/core/src/index.ts",
                    "packages/core/src/money.ts",
                ])]
            ),
        ]
    );
    assert!(m.unreached.is_empty());
    let m = draw(&t, &modified(&["packages/core/src/util/round.ts"]), &settings(Vec::new()));
    assert_eq!(m.tests.iter().map(|t| t.file.as_str()).collect::<Vec<_>>(), ["apps/web/test/cart.test.ts"]);
}

#[test]
fn an_import_type_and_a_dynamic_import_are_edges_where_cycles_drops_them() {
    let t = workspace();
    let m = draw(&t, &modified(&["packages/core/src/index.ts"]), &settings(Vec::new()));
    let tests: Vec<&str> = m.tests.iter().map(|t| t.file.as_str()).collect();
    // cart.ts reaches index.ts only through `import type`.
    assert_eq!(tests, ["apps/web/test/cart.test.ts", "apps/web/test/page.test.ts"]);
}

#[test]
fn unresolved_imports_are_the_ones_the_repository_should_hold_and_not_a_third_party_package() {
    let t = workspace();
    let m = draw(&t, &[], &settings(Vec::new()));
    let found: Vec<(&str, usize, &str)> =
        m.unresolved.iter().map(|u| (u.file.as_str(), u.line, u.target.as_str())).collect();
    assert_eq!(found, [("apps/web/src/broken.ts", 1, "@acme/core/nope"), ("apps/web/src/broken.ts", 2, "./missing")]);
}

#[test]
fn a_helper_beside_the_tests_is_walked_through_and_a_changed_test_reaches_itself() {
    let t = workspace();
    let changed = modified(&["apps/web/test/helpers/render.ts", "apps/web/test/cart.test.ts"]);
    let m = draw(&t, &changed, &settings(Vec::new()));
    let kinds: Vec<(&str, Kind)> = m.changed.iter().map(|c| (c.file.as_str(), c.kind)).collect();
    assert_eq!(kinds, [("apps/web/test/cart.test.ts", Kind::Test), ("apps/web/test/helpers/render.ts", Kind::Support)]);
    assert_eq!(
        paths(&m),
        vec![
            ("apps/web/test/cart.test.ts".to_owned(), vec![owned(&["apps/web/test/cart.test.ts"])]),
            (
                "apps/web/test/page.test.ts".to_owned(),
                vec![owned(&["apps/web/test/page.test.ts", "apps/web/test/helpers/render.ts"])]
            ),
        ]
    );
    assert!(m.unreached.is_empty(), "a helper is not source no test reaches");
}

#[test]
fn the_nearest_false_positive_a_test_folder_is_not_a_test_and_a_test_stops_the_walk() {
    // Were `test/` a test, the walk would stop at the helper and lose page.test.ts;
    // a test that imports another test is not reached through it.
    let mut t = workspace();
    t.files.push(SourceFile::new(
        PathBuf::from("x"),
        "apps/web/test/suite.test.ts".to_owned(),
        pack_of("x.ts").unwrap_or_else(|| unreachable!()),
        true,
        Scope::Runtime,
        "import \"./cart.test\";\n".to_owned(),
    ));
    t.files.sort_by(|a, b| a.rel.cmp(&b.rel));
    let m = draw(&t, &modified(&["apps/web/src/cart.ts"]), &settings(Vec::new()));
    assert_eq!(m.tests.iter().map(|t| t.file.as_str()).collect::<Vec<_>>(), ["apps/web/test/cart.test.ts"]);
}

#[test]
fn changed_source_no_test_reaches_is_unreached_and_a_file_no_pack_reads_is_other_and_a_deleted_one_is_not_walked() {
    let t = workspace();
    let changed = [
        ("packages/core/src/unused.ts", Status::Modified),
        ("README.md", Status::Added),
        ("packages/core/src/gone.ts", Status::Deleted),
    ];
    let m = draw(&t, &changed, &settings(Vec::new()));
    assert_eq!(m.unreached, ["packages/core/src/unused.ts"]);
    let kinds: Vec<(&str, Option<&str>, Kind)> =
        m.changed.iter().map(|c| (c.file.as_str(), c.language, c.kind)).collect();
    assert_eq!(
        kinds,
        [
            ("README.md", None, Kind::Other),
            ("packages/core/src/gone.ts", Some("javascript"), Kind::Source),
            ("packages/core/src/unused.ts", Some("javascript"), Kind::Source),
        ]
    );
    assert!(m.tests.is_empty());
}

fn python() -> Tree {
    tree(&[
        (
            "services/api/pyproject.toml",
            "[project]\nname = \"api\"\n\n[tool.setuptools.packages.find]\nwhere = [\"src\"]\n",
        ),
        ("services/api/src/api/__init__.py", ""),
        ("services/api/src/api/models.py", "class User:\n    pass\n"),
        ("services/api/src/api/handlers.py", "from api.models import User\n\ndef handle():\n    return User()\n"),
        ("services/api/src/api/odd.py", "from api.missing import thing\nimport os\nimport requests\n"),
        ("services/api/tests/conftest.py", "import pytest\n"),
        (
            "services/api/tests/test_handlers.py",
            "from api import handlers\n\ndef test_h():\n    assert handlers.handle()\n",
        ),
        (
            "services/worker/pyproject.toml",
            "[tool.poetry]\nname = \"worker\"\npackages = [{ include = \"worker\", from = \"src\" }]\n",
        ),
        ("services/worker/src/worker/__init__.py", ""),
        (
            "services/worker/src/worker/jobs.py",
            "from typing import TYPE_CHECKING\nfrom api.handlers import handle\nif TYPE_CHECKING:\n    from api.models import User\n\ndef run():\n    return handle()\n",
        ),
        ("services/worker/tests/test_jobs.py", "from worker.jobs import run\n\ndef test_run():\n    assert run()\n"),
        ("db/migrations/001_users.sql", "create table users (id int);\n"),
    ])
}

#[test]
fn absolute_python_imports_resolve_against_each_projects_src_root_across_packages() {
    let t = python();
    let m = draw(&t, &modified(&["services/api/src/api/models.py"]), &settings(Vec::new()));
    assert_eq!(
        paths(&m),
        vec![
            (
                "services/api/tests/test_handlers.py".to_owned(),
                vec![owned(&[
                    "services/api/tests/test_handlers.py",
                    "services/api/src/api/handlers.py",
                    "services/api/src/api/models.py",
                ])]
            ),
            // The import under `if TYPE_CHECKING:` is the shortest path.
            (
                "services/worker/tests/test_jobs.py".to_owned(),
                vec![owned(&[
                    "services/worker/tests/test_jobs.py",
                    "services/worker/src/worker/jobs.py",
                    "services/api/src/api/models.py",
                ])]
            ),
        ]
    );
    let found: Vec<(&str, &str)> = m.unresolved.iter().map(|u| (u.file.as_str(), u.target.as_str())).collect();
    assert_eq!(found, [("services/api/src/api/odd.py", "api.missing")], "os and requests are not the repository's");
}

#[test]
fn without_a_manifest_or_a_root_an_absolute_python_import_is_not_followed_and_a_config_root_follows_it() {
    let mut t = python();
    t.manifests.clear();
    let m = draw(&t, &modified(&["services/api/src/api/models.py"]), &settings(Vec::new()));
    assert!(m.tests.is_empty());
    assert_eq!(m.unreached, ["services/api/src/api/models.py"]);
    let mut s = settings(Vec::new());
    s.roots = owned(&["services/api/src", "services/worker/src/"]);
    let m = draw(&t, &modified(&["services/api/src/api/models.py"]), &s);
    assert_eq!(m.tests.len(), 2);
}

#[test]
fn a_rule_adds_its_tests_and_suites_for_a_change_no_import_reaches() {
    let t = python();
    let rule = |name: &str, when: &str| ImpactRule {
        name: name.to_owned(),
        when: owned(&[when]),
        tests: owned(&["services/api/tests/test_*.py"]),
        suites: owned(&["db-integration"]),
    };
    let s = settings(vec![rule("migrations", "db/migrations/**"), rule("never", "nowhere/**")]);
    let m = draw(&t, &[("db/migrations/001_users.sql", Status::Added)], &s);
    assert_eq!(
        m.rules,
        [RuleMatch {
            name: "migrations".to_owned(),
            matched: owned(&["db/migrations/001_users.sql"]),
            tests: owned(&["services/api/tests/test_handlers.py"]),
            suites: owned(&["db-integration"]),
        }]
    );
    assert_eq!(m.tests.len(), 1);
    let only = m.tests.first().unwrap_or_else(|| unreachable!());
    assert_eq!(
        (only.file.as_str(), only.reaches.len(), only.rules.clone()),
        ("services/api/tests/test_handlers.py", 0, owned(&["migrations"]))
    );
    assert!(m.unreached.is_empty(), "a SQL file is not source");
}

#[test]
fn the_same_trees_give_the_same_map_whatever_the_threads() {
    let t = python();
    let changed: BTreeMap<String, Status> =
        [("services/api/src/api/models.py".to_owned(), Status::Modified)].into_iter().collect();
    let s = settings(Vec::new());
    let draw_on = |workers| {
        map(&Input {
            files: &t.files,
            tree: &t.tree,
            manifests: &t.manifests,
            changed: &changed,
            support: &owned(RUN_TESTS),
            settings: &s,
            workers,
        })
    };
    let one = draw_on(1);
    for workers in [2, 8] {
        assert_eq!(draw_on(workers), one);
    }
}
