//! `tidemark impact` end to end (#54): a throwaway repository with a
//! TypeScript workspace, a Python `src/` layout and a rule; the map is checked
//! against the published schema and drawn twice, in two places, to the byte.
//!
//! Each test returns a `Result`: a step that cannot be taken fails the test
//! with its error, without `unwrap`.
use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

use serde_json::{Value, json};

type Outcome = Result<(), Box<dyn Error>>;

const GIT_ENV: &[(&str, &str)] = &[
    ("GIT_AUTHOR_NAME", "t"),
    ("GIT_AUTHOR_EMAIL", "t@example.test"),
    ("GIT_COMMITTER_NAME", "t"),
    ("GIT_COMMITTER_EMAIL", "t@example.test"),
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_CONFIG_NOSYSTEM", "1"),
];

struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch(name: &str) -> Result<Dir, Box<dyn Error>> {
    static N: AtomicU32 = AtomicU32::new(0);
    let unique = format!("tidemark-impact-{name}-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed));
    let dir = std::env::temp_dir().join(unique);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)?;
    Ok(Dir(dir))
}

fn write(root: &Path, rel: &str, body: &str) -> Outcome {
    let path = root.join(rel);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, body)?;
    Ok(())
}

fn git(root: &Path, args: &[&str]) -> Result<String, Box<dyn Error>> {
    let out = Command::new("git").args(args).current_dir(root).envs(GIT_ENV.iter().copied()).output()?;
    if !out.status.success() {
        return Err(format!("git {args:?}: {}", String::from_utf8_lossy(&out.stderr)).into());
    }
    Ok(String::from_utf8(out.stdout)?.trim().to_owned())
}

/// Exit code, stdout, stderr.
fn tidemark(root: &Path, args: &[&str]) -> Result<(i32, String, String), Box<dyn Error>> {
    let out = Command::new(env!("CARGO_BIN_EXE_tidemark"))
        .args(args)
        .current_dir(root)
        .envs(GIT_ENV.iter().copied())
        .output()?;
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    Ok((out.status.code().unwrap_or(-1), text(&out.stdout), text(&out.stderr)))
}

const CONFIG: &str = r#"{
  "impact": {
    "rules": [
      { "name": "migrations", "when": ["db/migrations/**"], "tests": ["svc/tests/test_*.py"], "suites": ["db"],
        "because": "the handlers query the tables a migration changes" }
    ]
  }
}"#;

const FILES: &[(&str, &str)] = &[
    (".tidemark/config.json", CONFIG),
    (
        "packages/core/package.json",
        r#"{ "name": "@acme/core", "exports": { ".": "./dist/index.js", "./money": "./src/money.ts" } }"#,
    ),
    ("packages/core/src/index.ts", "export * from \"./money\";\n"),
    ("packages/core/src/money.ts", "export const add = (a: number, b: number) => a + b;\n"),
    ("packages/core/src/old.ts", "export const old = 1;\n"),
    (
        "apps/web/src/cart.ts",
        "import { add } from \"@acme/core/money\";\nexport const cart = (a: number) => add(a, 1);\n",
    ),
    ("apps/web/test/helpers/render.ts", "import { add } from \"@acme/core\";\nexport const render = add;\n"),
    ("apps/web/test/cart.test.ts", "import { cart } from \"../src/cart\";\n"),
    ("apps/web/test/page.test.ts", "import { render } from \"./helpers/render\";\n"),
    ("svc/pyproject.toml", "[tool.setuptools.packages.find]\nwhere = [\"src\"]\n"),
    ("svc/src/app/__init__.py", ""),
    ("svc/src/app/models.py", "class User:\n    pass\n"),
    ("svc/src/app/handlers.py", "from app.models import User\n"),
    ("svc/tests/test_handlers.py", "from app import handlers\n"),
    ("db/migrations/001.sql", "create table t (id int);\n"),
];

/// The repository at its base commit, then one change on top: (repo, base).
fn changed_repo(name: &str) -> Result<(Dir, String), Box<dyn Error>> {
    let dir = scratch(name)?;
    let root = dir.0.clone();
    for (rel, body) in FILES {
        write(&root, rel, body)?;
    }
    git(&root, &["init", "-q", "-b", "main"])?;
    git(&root, &["add", "-A"])?;
    git(&root, &["commit", "-q", "-m", "base"])?;
    let base = git(&root, &["rev-parse", "HEAD"])?;
    write(&root, "packages/core/src/money.ts", "export const add = (a: number, b: number) => a + b + 0;\n")?;
    write(&root, "svc/src/app/models.py", "class User:\n    name = \"\"\n")?;
    write(&root, "svc/src/app/unused.py", "X = 1\n")?;
    write(&root, "db/migrations/002.sql", "alter table t add column n int;\n")?;
    write(&root, "apps/web/src/broken.ts", "import x from \"@acme/core/nope\";\n")?;
    std::fs::remove_file(root.join("packages/core/src/old.ts"))?;
    git(&root, &["add", "-A"])?;
    git(&root, &["commit", "-q", "-m", "change"])?;
    Ok((dir, base))
}

/// The value at a JSON pointer, or null.
fn found<'v>(v: &'v Value, pointer: &str) -> &'v Value {
    static NULL: Value = Value::Null;
    v.pointer(pointer).unwrap_or(&NULL)
}

/// `field` of each item of the list at `list`, as strings.
fn column<'v>(list: &'v Value, field: &str) -> Vec<&'v str> {
    list.as_array().into_iter().flatten().filter_map(|item| item.get(field)?.as_str()).collect()
}

#[test]
fn impact_writes_a_map_that_the_published_schema_accepts() -> Outcome {
    let (dir, base) = changed_repo("schema")?;
    let (code, out, err) = tidemark(&dir.0, &["impact", "--base", &base])?;
    assert_eq!(code, 0, "{err}");
    let map: Value = serde_json::from_str(&out)?;
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../schema/impact.schema.json");
    let schema: Value = serde_json::from_str(&std::fs::read_to_string(path)?)?;
    let mut problems = Vec::new();
    validate(&schema, &schema, &map, "", &mut problems);
    assert!(problems.is_empty(), "{problems:#?}\n{out}");
    assert_eq!(found(&map, "/base"), &json!({ "ref": base, "commit": base }));
    let changed: Vec<(&str, &str)> =
        column(found(&map, "/changed"), "file").into_iter().zip(column(found(&map, "/changed"), "kind")).collect();
    assert_eq!(
        changed,
        [
            ("apps/web/src/broken.ts", "source"),
            ("db/migrations/002.sql", "other"),
            ("packages/core/src/money.ts", "source"),
            ("packages/core/src/old.ts", "source"),
            ("svc/src/app/models.py", "source"),
            ("svc/src/app/unused.py", "source"),
        ]
    );
    let statuses = column(found(&map, "/changed"), "status");
    assert_eq!(statuses, ["added", "added", "modified", "deleted", "modified", "added"]);
    let tests = column(found(&map, "/tests"), "file");
    assert_eq!(tests, ["apps/web/test/cart.test.ts", "apps/web/test/page.test.ts", "svc/tests/test_handlers.py"]);
    assert_eq!(found(&map, "/tests/2/rules"), &json!(["migrations"]));
    assert_eq!(found(&map, "/unreached"), &json!(["apps/web/src/broken.ts", "svc/src/app/unused.py"]));
    assert_eq!(found(&map, "/unmapped"), &json!([]));
    assert_eq!(
        found(&map, "/unresolved"),
        &json!([{ "file": "apps/web/src/broken.ts", "line": 1, "target": "@acme/core/nope" }])
    );
    assert_eq!(found(&map, "/rules/0/suites"), &json!(["db"]));
    Ok(())
}

/// The radius (#203): each changed file code can depend on, with the files
/// that import it; then the same change read by the config's thresholds.
#[test]
fn impact_writes_what_depends_on_the_change_by_the_configs_thresholds() -> Outcome {
    let (dir, base) = changed_repo("radius")?;
    let (code, out, err) = tidemark(&dir.0, &["impact", "--base", &base])?;
    assert_eq!(code, 0, "{err}");
    let map: Value = serde_json::from_str(&out)?;
    // No entry for the deleted file or the migration nothing imports, and
    // the helper that imports the package is test code, not a dependent.
    assert_eq!(
        found(&map, "/radius"),
        &json!({
            "tier": "low",
            "dependents": 3,
            "thresholds": { "low": 1, "medium": 5, "high": 20 },
            "files": [
                { "file": "apps/web/src/broken.ts", "tier": "none", "direct": [], "transitive": 0 },
                { "file": "packages/core/src/money.ts", "tier": "low",
                  "direct": ["apps/web/src/cart.ts", "packages/core/src/index.ts"], "transitive": 2 },
                { "file": "svc/src/app/models.py", "tier": "low", "direct": ["svc/src/app/handlers.py"], "transitive": 1 },
                { "file": "svc/src/app/unused.py", "tier": "none", "direct": [], "transitive": 0 },
            ],
        }),
        "{out}"
    );
    let with_tiers = |tiers: Value| -> Result<(i32, String, String), Box<dyn Error>> {
        let mut config: Value = serde_json::from_str(CONFIG)?;
        let impact = config.get_mut("impact").and_then(Value::as_object_mut).ok_or("the config has no impact")?;
        impact.insert("tiers".to_owned(), tiers);
        write(&dir.0, ".tidemark/config.json", &config.to_string())?;
        tidemark(&dir.0, &["impact", "--base", &base])
    };
    let high: Value = serde_json::from_str(&with_tiers(json!({ "medium": 2, "high": 3 }))?.1)?;
    assert_eq!(found(&high, "/radius/tier"), "medium", "two files import money.ts");
    assert_eq!(found(&high, "/radius/files/2/tier"), "low");
    let (code, _, err) = with_tiers(json!({ "low": 3, "medium": 2 }))?;
    assert_eq!(code, 2);
    assert!(err.contains("impact.tiers: must rise"), "{err}");
    Ok(())
}

#[test]
fn the_same_trees_give_the_same_bytes_wherever_the_checkout_is() -> Outcome {
    let (one, base) = changed_repo("same-a")?;
    let (two, _) = changed_repo("same-b")?;
    let first = tidemark(&one.0, &["impact", "--base", &base])?.1;
    assert_eq!(tidemark(&one.0, &["impact", "--base", &base])?.1, first);
    // Another clone: its commit ids may differ (the dates do), so compare past them.
    let base_two = git(&two.0, &["rev-parse", "HEAD~1"])?;
    let second = tidemark(&two.0, &["impact", "--base", &base_two])?.1;
    assert_eq!(second.replace(&base_two, "BASE"), first.replace(&base, "BASE"));
    let out = one.0.join("map.json");
    let out_arg = out.to_str().ok_or("a temporary path that is not UTF-8")?;
    let (code, stdout, _) = tidemark(&one.0, &["impact", "--base", &base, "--output", out_arg])?;
    assert_eq!((code, stdout.as_str()), (0, ""));
    assert_eq!(std::fs::read_to_string(out)?, first);
    Ok(())
}

/// `exclude` says what Tidemark judges, not what a test can import (#56): a
/// test importing an excluded file is reached when it changes.
#[test]
fn a_test_importing_an_excluded_file_is_reached_when_it_changes() -> Outcome {
    let dir = scratch("exclude")?;
    let root = dir.0.clone();
    write(&root, ".tidemark/config.json", r#"{ "exclude": ["hooks/**"] }"#)?;
    write(&root, "hooks/guard.mjs", "export const guard = 1;\n")?;
    write(&root, "test/guard.test.mjs", "import { guard } from \"../hooks/guard.mjs\";\n")?;
    git(&root, &["init", "-q", "-b", "main"])?;
    git(&root, &["add", "-A"])?;
    git(&root, &["commit", "-q", "-m", "base"])?;
    let base = git(&root, &["rev-parse", "HEAD"])?;
    write(&root, "hooks/guard.mjs", "export const guard = 2;\n")?;
    let (code, out, err) = tidemark(&root, &["impact", "--base", &base])?;
    assert_eq!(code, 0, "{err}");
    let map: Value = serde_json::from_str(&out)?;
    assert_eq!(found(&map, "/changed/0/kind"), "source", "{out}");
    assert_eq!(column(found(&map, "/tests"), "file"), ["test/guard.test.mjs"], "{out}");
    assert_eq!(found(&map, "/unresolved"), &json!([]), "{out}");
    Ok(())
}

#[test]
fn impact_never_exits_1_and_a_usage_config_or_git_problem_exits_2() -> Outcome {
    let (dir, base) = changed_repo("errors")?;
    let (code, _, err) = tidemark(&dir.0, &["impact"])?;
    assert_eq!(code, 2);
    assert!(err.contains("impact needs --base"), "{err}");
    let (code, _, err) = tidemark(&dir.0, &["impact", "--base", "no-such-ref"])?;
    assert_eq!(code, 2);
    assert!(err.contains("\"no-such-ref\" is not a commit"), "{err}");
    write(&dir.0, ".tidemark/config.json", r#"{ "impact": { "rules": [{ "name": "x", "when": ["a/**"] }] } }"#)?;
    let (code, _, err) = tidemark(&dir.0, &["impact", "--base", &base])?;
    assert_eq!(code, 2);
    assert!(err.contains("impact.rules[0]: needs `tests` or `suites`"), "{err}");
    let (code, out, _) = tidemark(&dir.0, &["impact", "--help"])?;
    assert_eq!(code, 0);
    assert!(out.contains("Never 1."), "{out}");
    Ok(())
}

/// Whether `v` is of the JSON Schema `type` named.
fn is_type(v: &Value, name: &str) -> bool {
    match name {
        "object" => v.is_object(),
        "array" => v.is_array(),
        "string" => v.is_string(),
        "integer" => v.is_u64() || v.is_i64(),
        "null" => v.is_null(),
        _ => false,
    }
}

/// The part of JSON Schema `impact.schema.json` uses, and nothing more: a
/// keyword it does not know is a problem, so the schema cannot outgrow the
/// check unnoticed.
fn validate(root: &Value, schema: &Value, v: &Value, at: &str, problems: &mut Vec<String>) {
    let Some(s) = schema.as_object() else { return problems.push(format!("{at}: schema is not an object")) };
    for (key, rule) in s {
        let fails = match key.as_str() {
            "$schema" | "$id" | "title" | "description" | "$defs" => false,
            "$ref" => {
                let name = rule.as_str().and_then(|r| r.strip_prefix("#/$defs/")).unwrap_or_default();
                validate(root, found(root, &format!("/$defs/{name}")), v, at, problems);
                false
            }
            "type" => {
                let names: Vec<&str> = match rule {
                    Value::Array(ts) => ts.iter().filter_map(Value::as_str).collect(),
                    other => other.as_str().into_iter().collect(),
                };
                !names.iter().any(|t| is_type(v, t))
            }
            "const" => v != rule,
            "enum" => !rule.as_array().is_some_and(|options| options.contains(v)),
            "pattern" => {
                let re = regex::Regex::new(rule.as_str().unwrap_or_default());
                !re.is_ok_and(|re| v.as_str().is_some_and(|t| re.is_match(t)))
            }
            "minimum" => v.as_f64().zip(rule.as_f64()).is_some_and(|(n, min)| n < min),
            "minItems" => v.as_array().zip(rule.as_u64()).is_some_and(|(a, min)| (a.len() as u64) < min),
            "required" => {
                rule.as_array().into_iter().flatten().any(|n| v.get(n.as_str().unwrap_or_default()).is_none())
            }
            "properties" => {
                for (name, sub) in rule.as_object().into_iter().flatten() {
                    if let Some(value) = v.get(name) {
                        validate(root, sub, value, &format!("{at}/{name}"), problems);
                    }
                }
                // The schema is open, so a consumer tolerates fields added
                // later; what Tidemark writes is held to it closed.
                let known = rule.as_object();
                let extra = v.as_object().into_iter().flatten().map(|(n, _)| n);
                extra.filter(|n| !known.is_some_and(|k| k.contains_key(*n))).for_each(|n| {
                    problems.push(format!("{at}/{n}: written, but not in the schema"));
                });
                false
            }
            "items" => {
                for (i, item) in v.as_array().into_iter().flatten().enumerate() {
                    validate(root, rule, item, &format!("{at}/{i}"), problems);
                }
                false
            }
            _ => true,
        };
        if fails {
            problems.push(format!("{at}: fails `{key}`: {rule}"));
        }
    }
}
