use serde_json::json;

use super::*;
use crate::checks::escape_hatches::testkit::run;

fn found(files: &[(&str, &str)], settings: Value) -> Vec<String> {
    run(&Env, files, settings).iter().map(|f| format!("{}:{}:{}:{}", f.rule, f.key, f.file, f.line)).collect()
}

#[test]
fn a_read_missing_from_the_nearest_env_example_a_declared_one_passes() {
    let got = found(
        &[
            ("svc/.env.example", "DATABASE_URL=\n# OPTIONAL_FLAG=1\nexport EXPORTED=1\n"),
            (
                "svc/src/a.ts",
                "const a = process.env.DATABASE_URL; const b = process.env.OPTIONAL_FLAG;\n\
                 const c = process.env.SECRET_KEY; const d = process.env.EXPORTED;\n",
            ),
        ],
        json!({}),
    );
    assert_eq!(got, ["undeclared:SECRET_KEY:svc/.env.example:0"]);
}

#[test]
fn with_a_boundary_a_read_outside_it_is_a_finding() {
    let got = found(
        &[
            (".env.example", "A=\n"),
            ("src/config.ts", "export const a = process.env.A;\n"),
            ("src/route.ts", "const a = process.env.A;\n"),
        ],
        json!({"boundary": ["src/config.ts"]}),
    );
    assert_eq!(got, ["outside-boundary:A:src/route.ts:1"]);
}

#[test]
fn every_language_reads_by_its_own_forms() {
    let got = found(
        &[
            (".env.example", "\n"),
            (
                "a.ts",
                "process.env[\"JS_BRACKET\"];\nimport.meta.env.JS_META;\nconst { JS_DESTRUCTURED } = process.env;\n",
            ),
            (
                "b.py",
                "import os\nos.environ.get(\"PY_GET\")\nos.getenv('PY_GETENV', 'x')\nos.environ[\"PY_INDEX\"]\nenviron['PY_BARE']\n",
            ),
            ("c.jl", "ENV[\"JL_INDEX\"]\nget(ENV, \"JL_GET\", \"x\")\nhaskey(ENV, \"JL_HAS\")\n"),
        ],
        json!({}),
    );
    let names: Vec<&str> = got.iter().map(|g| g.split(':').nth(1).unwrap()).collect();
    assert_eq!(
        names,
        [
            "JS_BRACKET",
            "JS_META",
            "JS_DESTRUCTURED",
            "PY_GET",
            "PY_GETENV",
            "PY_INDEX",
            "PY_BARE",
            "JL_INDEX",
            "JL_GET",
            "JL_HAS"
        ]
    );
}

#[test]
fn a_read_in_a_comment_or_a_string_and_platform_variables_are_not_reads() {
    let got = found(
        &[
            (
                "a.ts",
                "// process.env.IN_COMMENT\nconst s = 'process.env.IN_STRING';\nprocess.env.NODE_ENV;\nprocess.env.npm_config_x;\nprocess.env.lower;\n",
            ),
            ("b.py", "# os.environ['IN_COMMENT']\ns = \"os.getenv('IN_STRING')\"\nsettings.get('NOT_ENV')\n"),
            ("d.rs", "const V: &str = env!(\"CARGO_PKG_VERSION\");\n"),
        ],
        json!({}),
    );
    assert!(got.is_empty(), "{got:?}");
    // The nearest false positive: a Rust read that is not the build's own.
    assert_eq!(
        found(&[("d.rs", "fn f() { let _ = std::env::var(\"TOKEN\"); }\n")], json!({})),
        ["undeclared:TOKEN:d.rs:1"]
    );
}

#[test]
fn without_an_env_example_the_read_is_reported_where_it_is_once_per_name() {
    let got =
        found(&[("a.py", "import os\nos.getenv('A')\nos.getenv('A')\n"), ("b.py", "os.getenv('A')\n")], json!({}));
    assert_eq!(got, ["undeclared:A:a.py:2"]);
}

#[test]
fn tests_and_tooling_are_not_read() {
    let got = found(&[("a.test.ts", "process.env.A;\n"), ("dev/b.ts", "process.env.B;\n")], json!({}));
    assert!(got.is_empty());
}

#[test]
fn settings_are_checked() {
    let check = |v: Value| Env.validate(v.as_object().unwrap());
    assert_eq!(check(json!({"boundary": ["src/**"]})), Ok(()));
    assert!(check(json!({"boundary": "src/**"})).is_err());
    assert_eq!(check(json!({"boundry": []})), Err("boundry: unknown setting".to_owned()));
}

/// Windows sets these for every process, as POSIX sets `HOME` and `PATH`.
#[test]
fn windows_variables_are_the_platform_s_an_app_s_own_beside_them_is_not() {
    let src = "import os\nos.environ['APPDATA']\nos.environ['SYSTEMROOT']\nos.environ.get('PROGRAMDATA')\n\
               os.environ['HOME']\nos.environ['PATH']\nos.getenv('SystemRoot')\nos.getenv('APPDATA_DIR')\n";
    let files = [(".env.example", "A=\n"), ("src/m.py", src)];
    assert_eq!(found(&files, json!({})), ["undeclared:APPDATA_DIR:.env.example:0"]);
    let bounded = found(&files, json!({"boundary": ["src/config.py"]}));
    assert_eq!(bounded, ["outside-boundary:APPDATA_DIR:src/m.py:8", "undeclared:APPDATA_DIR:.env.example:0"]);
}

#[test]
fn what_the_bundler_sets_on_import_meta_env_is_not_the_apps_to_declare() {
    let own = "if (import.meta.env.DEV || import.meta.env.SSR) go(import.meta.env.BASE_URL, import.meta.env.SITE);\n";
    assert!(found(&[("a.ts", own)], json!({})).is_empty());
    // Elsewhere the same names are the app's.
    let app = "go(process.env.BASE_URL, import.meta.env.VITE_DEV);\n";
    let got = found(&[("a.ts", app)], json!({}));
    assert_eq!(got, ["undeclared:BASE_URL:a.ts:1", "undeclared:VITE_DEV:a.ts:1"]);
}
