use std::path::{Path, PathBuf};

use super::*;

fn keys(files: &[(&str, &str)], settings: serde_json::Value) -> Vec<String> {
    let sources: Vec<SourceFile> = files
        .iter()
        .map(|(rel, text)| {
            let pack = crate::lang::pack_of(rel).unwrap();
            let is_test = rel.starts_with("test/") || rel.starts_with("tests/");
            let scope = if rel.starts_with("scripts/") { Scope::Tooling } else { Scope::Runtime };
            SourceFile::new(PathBuf::from(rel), (*rel).to_owned(), pack, is_test, scope, (*text).to_owned())
        })
        .collect();
    let ctx = Ctx::new(Path::new("."), &sources);
    let settings = settings.as_object().cloned().unwrap_or_default();
    assert_eq!(TestOnlyCode.validate(&settings), Ok(()));
    let mut out: Vec<String> = TestOnlyCode
        .run(&ctx, &settings)
        .into_iter()
        .filter_map(|o| match o {
            Output::Finding(f) => Some(format!("{}:{}:{}", f.file, f.rule, f.key)),
            _ => None,
        })
        .collect();
    out.sort();
    out
}

const PAGE: &str = "import { used } from \"../lib/used\";\nimport { aliased } from \"@/lib/aliased\";\nimport {\n  a,\n  b,\n} from \"../lib/spread\";\n";

const FILES: &[(&str, &str)] = &[
    ("src/lib/themeStore.ts", "export const store = {};\n"),
    ("src/lib/used.ts", "export const used = 1;\n"),
    ("src/lib/aliased.ts", "export const aliased = 1;\n"),
    ("src/lib/spread.ts", "export const a = 1, b = 2;\n"),
    ("src/app/page.tsx", PAGE),
    ("src/app/cron.ts", "export const run = () => 1;\n"),
    ("pkg/worker.py", "def run():\n    pass\n"),
    ("pkg/cli_tool.py", "if __name__ == \"__main__\":\n    run()\n"),
    (
        "test/a.test.ts",
        "import { store } from \"../src/lib/themeStore\";\nimport { used } from \"../src/lib/used\";\nimport { run } from \"../src/app/cron\";\n",
    ),
    ("tests/test_worker.py", "from pkg import worker\nfrom pkg.cli_tool import run\n"),
];

#[test]
fn a_runtime_module_only_tests_import_and_entry_points_aliases_and_spread_imports_are_used() {
    assert_eq!(
        keys(FILES, serde_json::json!({})),
        [
            "pkg/worker.py:test-only:test-only",
            "src/app/cron.ts:test-only:test-only",
            "src/lib/themeStore.ts:test-only:test-only"
        ]
    );
}

#[test]
fn an_entry_the_repository_lists_is_used() {
    assert_eq!(
        keys(FILES, serde_json::json!({ "entries": ["src/app/cron.ts"] })),
        ["pkg/worker.py:test-only:test-only", "src/lib/themeStore.ts:test-only:test-only"]
    );
}

#[test]
fn require_dynamic_import_reexport_and_python_relative_imports_are_uses() {
    let files = [
        ("src/a.js", "export const a = 1;\n"),
        ("src/b.js", "export const b = 1;\n"),
        ("src/c.ts", "export const c = 1;\n"),
        (
            "src/main.js",
            "const a = require(\"./a\");\nconst b = await import(\"./b.js\");\nexport { c } from \"./c\";\n",
        ),
        ("pkg/sub/helpers.py", "X = 1\n"),
        ("pkg/sub/run.py", "from . import helpers\n"),
        ("pkg/sub/__init__.py", ""),
        (
            "test/all.test.js",
            "import { a } from \"../src/a\";\nimport { b } from \"../src/b\";\nimport { c } from \"../src/c\";\n",
        ),
        ("tests/test_sub.py", "from pkg.sub import helpers\nfrom pkg.sub.run import x\n"),
    ];
    // `run` is imported by a test only, and nothing names it: it is reported.
    assert_eq!(keys(&files, serde_json::json!({})), ["pkg/sub/run.py:test-only:test-only"]);
}

#[test]
fn tooling_a_shebang_and_a_module_no_test_imports_are_not_reported() {
    let files = [
        ("scripts/gen.ts", "export const g = 1;\n"),
        ("src/tool.mjs", "#!/usr/bin/env node\nexport const t = 1;\n"),
        ("src/orphan.ts", "export const o = 1;\n"),
        ("test/t.test.ts", "import { g } from \"../scripts/gen\";\nimport { t } from \"../src/tool.mjs\";\n"),
    ];
    assert_eq!(keys(&files, serde_json::json!({})), Vec::<String>::new());
}

#[test]
fn a_module_importing_itself_is_not_a_runtime_use() {
    // The line scanner counted the self-import's name as a runtime mention,
    // which kept the module quiet; naming yourself uses nothing.
    let files = [("src/x/a.ts", "export * from \"./a\";\n"), ("test/a.test.ts", "import { a } from \"../src/x/a\";\n")];
    assert_eq!(keys(&files, serde_json::json!({})), ["src/x/a.ts:test-only:test-only"]);
}

#[test]
fn settings_are_checked() {
    let mut s = serde_json::Map::new();
    s.insert("entries".into(), serde_json::json!(["a.ts"]));
    assert_eq!(TestOnlyCode.validate(&s), Ok(()));
    s.insert("entries".into(), serde_json::json!([1]));
    assert_eq!(TestOnlyCode.validate(&s), Err("entries: must be an array of strings".to_owned()));
    s.clear();
    s.insert("entry".into(), serde_json::json!([]));
    assert_eq!(TestOnlyCode.validate(&s), Err("entry: unknown setting".to_owned()));
}

#[test]
fn a_file_a_package_json_script_runs_is_wired_in_one_no_script_names_is_not() {
    // #121: `pnpm migrate` runs it; the test importing its helpers is not its only use.
    let root = std::env::temp_dir().join(format!("tidemark-test-only-{}", std::process::id()));
    let manifest = r#"{"scripts": {"migrate": "node --import tsx src/migrate.ts", "seed": "tsx ./src/seed"}}"#;
    std::fs::create_dir_all(root.join("modules/api")).unwrap();
    std::fs::write(root.join("modules/api/package.json"), manifest).unwrap();
    let files = [
        ("modules/api/src/migrate.ts", "export async function migrate() {}\nawait migrate();\n"),
        ("modules/api/src/seed.ts", "export const seed = () => 1;\n"),
        ("modules/api/src/orphan.ts", "export const o = 1;\n"),
        (
            "modules/api/test/helpers.ts",
            "import { migrate } from \"../src/migrate\";\nimport { seed } from \"../src/seed\";\nimport { o } from \"../src/orphan\";\n",
        ),
    ];
    let sources: Vec<SourceFile> = files
        .iter()
        .map(|(rel, text)| {
            let pack = crate::lang::pack_of(rel).unwrap();
            let is_test = rel.contains("/test/");
            SourceFile::new(PathBuf::from(rel), (*rel).to_owned(), pack, is_test, Scope::Runtime, (*text).to_owned())
        })
        .collect();
    let others = vec!["modules/api/package.json".to_owned()];
    let ctx = Ctx { others: &others, ..Ctx::new(&root, &sources) };
    let found: Vec<String> = TestOnlyCode
        .run(&ctx, &serde_json::Map::new())
        .into_iter()
        .filter_map(|o| match o {
            Output::Finding(f) => Some(f.file),
            _ => None,
        })
        .collect();
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(found, ["modules/api/src/orphan.ts"]);
}

#[test]
fn rust_modules_are_not_read_a_parents_mod_reaches_each() {
    // See lang/rust/gates.rs: in Rust what only tests use is an item, not a module.
    let files = [
        ("src/lib.rs", "mod store;\n"),
        ("src/store.rs", "pub fn put() {}\n"),
        ("tests/store.rs", "use crate::store::put;\n"),
    ];
    assert!(keys(&files, serde_json::json!({})).is_empty());
}
