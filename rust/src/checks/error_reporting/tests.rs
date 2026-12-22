use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use super::{ErrorReporting, ID};
use crate::checks::Check;
use crate::engine::run::{RunOptions, run_checks};

struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const NODE: &str = r#"{ "entries": [
  { "manifest": "package.json", "sdk": "@sentry/node", "init": "src/instrument.ts" } ] }"#;
const PYTHON: &str = r#"{ "entries": [
  { "manifest": "pyproject.toml", "sdk": "sentry-sdk", "init": "app/observability.py" } ] }"#;

const PACKAGE: &str = r#"{ "name": "x", "dependencies": { "@sentry/node": "^9.0.0" } }"#;
const PYPROJECT: &str = "[project]\nname = \"x\"\ndependencies = [\n  \"sentry-sdk[fastapi]>=2.0\",\n]\n";

const NODE_INIT: &str = "import * as Sentry from \"@sentry/node\";\n\n\
Sentry.init({\n  dsn: process.env.SENTRY_DSN,\n  sendDefaultPii: false,\n  tracesSampleRate: 0,\n});\n";
const PYTHON_INIT: &str = "import os\nimport sentry_sdk\n\n\
sentry_sdk.init(\n    dsn=os.environ.get(\"SENTRY_DSN\"),\n    traces_sample_rate=0.0,\n)\n";

/// A test that mocks the SDK and writes a fake DSN: outside every entry, so never read.
const MOCK: &str = "jest.mock(\"@sentry/node\");\n\
Sentry.init({ dsn: \"https://abc123@o1.ingest.sentry.io/42\", sendDefaultPii: true, tracesSampleRate: 1.0 });\n";

/// `rule line` of each finding, over the files given beside a mocking test.
fn findings(settings: &str, files: &[(&str, &str)]) -> Vec<String> {
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::SeqCst);
    let repo = Repo(std::env::temp_dir().join(format!("tidemark-error-reporting-{}-{n}", std::process::id())));
    let _ = std::fs::remove_dir_all(&repo.0);
    let config = format!(r#"{{ "checks": {{ "{ID}": {settings} }} }}"#);
    let fixed = [(".tidemark/config.json", config.as_str()), ("test/instrument.test.ts", MOCK)];
    for (rel, text) in fixed.iter().chain(files) {
        let path = repo.0.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let options = RunOptions { only: Some(vec![ID.to_owned()]), ..RunOptions::default() };
    let run = run_checks(&repo.0, &options).unwrap();
    run.findings.into_iter().map(|f| format!("{} {} {}", f.file, f.rule, f.line)).collect()
}

fn node(manifest: &str, init: &str) -> Vec<String> {
    findings(NODE, &[("package.json", manifest), ("src/instrument.ts", init)])
}

fn python(manifest: &str, init: &str) -> Vec<String> {
    findings(PYTHON, &[("pyproject.toml", manifest), ("app/observability.py", init)])
}

const NONE: [&str; 0] = [];

#[test]
fn a_safe_setup_passes_and_a_mocking_test_is_not_read() {
    assert_eq!(node(PACKAGE, NODE_INIT), NONE);
    assert_eq!(python(PYPROJECT, PYTHON_INIT), NONE);
    let poetry = "[tool.poetry.dependencies]\npython = \"^3.12\"\nsentry-sdk = \"^2\"\n";
    assert_eq!(python(poetry, PYTHON_INIT), NONE, "poetry's table");
    let dev = r#"{ "devDependencies": { "@sentry/node": "9" } }"#;
    assert_eq!(node(dev, NODE_INIT), NONE, "bundled from devDependencies");
}

#[test]
fn off_until_entries_is_written_and_on_with_none_it_says_so() {
    assert_eq!(findings("{}", &[]), NONE);
    assert_eq!(findings("true", &[]), NONE);
    assert_eq!(findings(r#"{ "entries": [] }"#, &[]), [".tidemark/config.json not-configured 0"]);
}

#[test]
fn an_sdk_the_manifest_does_not_list_fails() {
    let other = r#"{ "dependencies": { "@sentry/node-extra": "1" }, "description": "@sentry/node" }"#;
    assert_eq!(node(other, NODE_INIT), ["package.json sdk-missing 0"]);
    assert_eq!(findings(NODE, &[("src/instrument.ts", NODE_INIT)]), ["package.json sdk-missing 0"], "gone");
    let commented = "[project]\ndependencies = [\n  # \"sentry-sdk\",\n  \"sentry-sdk-extra\",\n]\n";
    assert_eq!(python(commented, PYTHON_INIT), ["pyproject.toml sdk-missing 0"]);
}

#[test]
fn an_init_file_that_is_gone_or_calls_no_init_fails() {
    assert_eq!(findings(NODE, &[("package.json", PACKAGE)]), ["src/instrument.ts init-missing 0"]);
    let imported = "import * as Sentry from \"@sentry/node\";\n// Sentry.init({ dsn: process.env.SENTRY_DSN });\n";
    assert_eq!(node(PACKAGE, imported), ["src/instrument.ts init-missing 0"]);
    let py = "import sentry_sdk\n# sentry_sdk.init()\n";
    assert_eq!(python(PYPROJECT, py), ["app/observability.py init-missing 0"]);
}

#[test]
fn a_literal_dsn_fails_and_one_read_from_the_environment_passes() {
    let literal = NODE_INIT.replace("process.env.SENTRY_DSN", "\"https://0123abcd@o42.ingest.sentry.io/7\"");
    assert_eq!(node(PACKAGE, &literal), ["src/instrument.ts dsn-literal 4"]);
    let fallback =
        NODE_INIT.replace("process.env.SENTRY_DSN", "process.env.SENTRY_DSN ?? 'https://k@sentry.example/1'");
    assert_eq!(node(PACKAGE, &fallback), ["src/instrument.ts dsn-literal 4"], "a fallback is a literal");
    let py = PYTHON_INIT.replace("os.environ.get(\"SENTRY_DSN\")", "\"https://key:secret@sentry.example/12\"");
    assert_eq!(python(PYPROJECT, &py), ["app/observability.py dsn-literal 5"]);
    let docs = NODE_INIT.replace("Sentry.init", "// See https://docs.sentry.io/platforms/node/\nSentry.init");
    assert_eq!(node(PACKAGE, &docs), NONE, "a URL with no key is not a DSN");
}

#[test]
fn default_pii_fails_and_switched_off_passes() {
    let on = NODE_INIT.replace("sendDefaultPii: false", "sendDefaultPii: true");
    assert_eq!(node(PACKAGE, &on), ["src/instrument.ts pii 5"]);
    let py = PYTHON_INIT.replace("traces_sample_rate=0.0,", "send_default_pii=True,");
    assert_eq!(python(PYPROJECT, &py), ["app/observability.py pii 6"]);
    let off = PYTHON_INIT.replace("traces_sample_rate=0.0,", "send_default_pii=False,");
    assert_eq!(python(PYPROJECT, &off), NONE);
}

#[test]
fn a_trace_rate_above_zero_fails_and_zero_or_read_passes() {
    let sampled = NODE_INIT.replace("tracesSampleRate: 0", "tracesSampleRate: 0.25");
    assert_eq!(node(PACKAGE, &sampled), ["src/instrument.ts traces 6"]);
    let py = PYTHON_INIT.replace("traces_sample_rate=0.0", "traces_sample_rate=1.0");
    assert_eq!(python(PYPROJECT, &py), ["app/observability.py traces 6"]);
    let read = NODE_INIT.replace("tracesSampleRate: 0", "tracesSampleRate: Number(process.env.TRACES ?? 0)");
    assert_eq!(node(PACKAGE, &read), NONE);
}

#[test]
fn a_misspelt_or_incomplete_entry_is_refused() {
    for settings in [
        serde_json::json!({ "entry": [] }),
        serde_json::json!({ "entries": {} }),
        serde_json::json!({ "entries": [{ "manifest": "package.json", "sdk": "@sentry/node" }] }),
        serde_json::json!({ "entries": [{ "manifest": "package.json", "sdk": "", "init": "a.ts" }] }),
        serde_json::json!({ "entries": [{ "manifest": "p", "sdk": "s", "init": "i", "dsn": "x" }] }),
    ] {
        assert!(ErrorReporting.validate(settings.as_object().unwrap()).is_err(), "{settings}");
    }
    let good = serde_json::json!({ "entries": [{ "manifest": "p", "sdk": "s", "init": "i" }] });
    assert!(ErrorReporting.validate(good.as_object().unwrap()).is_ok());
}
