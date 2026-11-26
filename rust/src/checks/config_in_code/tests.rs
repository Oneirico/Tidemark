use serde_json::json;

use super::*;
use crate::checks::escape_hatches::testkit::run;
use crate::checks::finding::Severity;

fn found(files: &[(&str, &str)]) -> Vec<Finding> {
    run(&ConfigInCode, files, json!({}))
}

/// `rule@line:severity`, in order.
fn rules_of(files: &[(&str, &str)]) -> Vec<String> {
    found(files).iter().map(|f| format!("{}@{}:{}", f.rule, f.line, f.severity.as_str())).collect()
}

#[test]
fn every_pattern_compiles() {
    assert!(rules::every_pattern().iter().all(Option::is_some));
}

#[test]
fn an_env_read_that_falls_back_to_localhost_in_every_language() {
    let fs = found(&[
        ("a.ts", "const u = process.env.SOLVE_URL ?? \"http://127.0.0.1:8390\";\n"),
        ("b.py", "u = os.environ.get(\"SOLVE_URL\", \"http://127.0.0.1:8390\")\n"),
        ("c.jl", "u = get(ENV, \"SOLVE_URL\", \"http://127.0.0.1:8390\")\n"),
        ("d.sh", "u=\"${SOLVE_URL:-http://127.0.0.1:8390}\"\n"),
    ]);
    assert_eq!(fs.len(), 4, "{fs:?}");
    assert!(fs.iter().all(|f| f.rule == "env-default" && f.severity == Severity::Medium && f.key == "SOLVE_URL"));
}

#[test]
fn an_environment_name_default_is_fail_open() {
    let fs = found(&[("a.py", "env = os.environ.get(\"APP_ENV\", \"dev\")\n")]);
    assert_eq!(fs.len(), 1);
    assert_eq!(fs[0].rule, "env-default");
    assert!(fs[0].message.contains("fail-open"));
}

#[test]
fn a_credential_fallback_is_high_an_empty_one_is_nothing() {
    let got = rules_of(&[(
        "a.ts",
        "const t = process.env.API_TOKEN || 'sk-123456';\nconst u = process.env.API_TOKEN ?? '';\nconst v = process.env.NAME ?? 'plain';\n",
    )]);
    assert_eq!(got, ["env-default@1:high"]);
}

fn with_own_domain(source: &str) -> Vec<String> {
    let files = [(".tidemark/config.json", r#"{"ownDomains": ["acme.io"]}"#), ("a.ts", source)];
    found(&files).iter().map(|f| format!("{}:{}", f.line, f.severity.as_str())).collect()
}

#[test]
fn own_domains_are_high_vendors_low_namespaces_docs_and_templates_are_nothing() {
    let src = [
        "const app = \"https://app.acme.io/x\";",
        "const api = \"https://api.vendor.com\";",
        "const ns = \"http://schemas.openxmlformats.org/spreadsheetml/2006/main\";",
        "const doc = \"https://github.com/acme/repo\";",
        "const t = `https://${host}/v1`;",
        "const base = new URL(p, \"http://x\");",
        "// see https://app.acme.io in a comment",
    ]
    .join("\n");
    assert_eq!(with_own_domain(&src), ["1:high", "2:low"]);
}

#[test]
fn loopback_private_and_service_endpoints() {
    let src = "a = 'localhost:3000'\nb = 'http://10.0.0.5/x'\nc = 'redis://cache:6379'\nd = 'mentions localhost'\n";
    assert_eq!(
        rules_of(&[("a.py", src)]),
        ["endpoint-literal@1:medium", "endpoint-literal@2:high", "endpoint-literal@3:medium"]
    );
}

#[test]
fn a_literal_a_value_is_compared_with_is_not_an_endpoint() {
    // `host != "localhost"` tests a value; the same literal assigned configures one.
    let rs = "fn f(host: &str) -> bool { host != \"localhost\" }\nconst H: &str = \"localhost\";\n";
    assert_eq!(rules_of(&[("a.rs", rs)]), ["endpoint-literal@2:medium"]);
    let ts = "if (host === 'localhost') {}\nconst h = 'localhost';\n";
    assert_eq!(rules_of(&[("a.ts", ts)]), ["endpoint-literal@2:medium"]);
}

/// The key is the URL as written, up to whitespace: what it names, not where.
#[test]
fn an_endpoint_key_is_the_url_as_written() {
    let fs = found(&[("a.py", "u = \"https://api.vendor.com/v1?q=1 and more\"\n")]);
    assert_eq!(fs[0].key, "https://api.vendor.com/v1?q=1");
}

#[test]
fn a_url_in_a_docstring_is_prose() {
    let src = "def f():\n    \"\"\"Calls https://api.vendor.com for you.\"\"\"\n    return 1\n";
    assert!(found(&[("a.py", src)]).is_empty());
}

#[test]
fn credentials_literals_caught_references_and_placeholders_not() {
    let src = [
        "const password = \"hunter22\";",
        "const token = process.env.TOKEN ?? \"\";",
        "const apiKey = \"__FROM_SECRET_STORE__\";",
        "const url = \"postgres://app:s3cret@db:5432/app\";",
        "const url2 = `postgres://app:${pw}@db/app`;",
        "const tokenize = \"porter\";",
        "fetch(u, { credentials: \"same-origin\" });",
    ]
    .join("\n");
    let got: Vec<String> = rules_of(&[("a.ts", &src)]).into_iter().filter(|r| r.starts_with("credential")).collect();
    assert_eq!(got, ["credential-literal@1:high", "credential-literal@4:high"]);
}

#[test]
fn credentials_in_every_form_a_language_assigns() {
    let ts = "const o = { \"api_key\": 'abcd1234' };\nthis.token = 'abcd1234';\nclass C { secret = 'abcd1234' }\n\
              function f(password = 'abcd1234') {}\nconst msg = { token: 'please log in again' };\n";
    let py = "f(token='abcd1234')\nd = {'password': 'abcd1234'}\nself.api_key = r'abcd1234'\nTOKEN = 'API_TOKEN'\n";
    let jl = "token = \"abcd1234\"\nf(; password = \"abcd1234\")\nDict(\"secret\" => \"abcd1234\")\n";
    let sh = "token='abcd1234'\nPASSWORD=\"$FROM_ENV\"\n";
    let got: Vec<(String, u32, String)> = found(&[("a.ts", ts), ("b.py", py), ("c.jl", jl), ("d.sh", sh)])
        .into_iter()
        .map(|f| (f.file, f.line, f.key))
        .collect();
    let expected = [
        ("a.ts", 1, "api_key"),
        ("a.ts", 2, "token"),
        ("a.ts", 3, "secret"),
        ("a.ts", 4, "password"),
        ("b.py", 1, "token"),
        ("b.py", 2, "password"),
        ("b.py", 3, "api_key"),
        ("c.jl", 1, "token"),
        ("c.jl", 2, "password"),
        ("c.jl", 3, "secret"),
        ("d.sh", 1, "token"),
    ];
    let expected: Vec<(String, u32, String)> =
        expected.iter().map(|(f, l, k)| ((*f).to_owned(), *l, (*k).to_owned())).collect();
    assert_eq!(got, expected);
}

#[test]
fn a_credential_message_masks_the_value() {
    let fs = found(&[("a.py", "password = 'hunter22'\n")]);
    assert_eq!(fs[0].message, "password is assigned a literal (hu…(8 chars))");
    assert!(!fs[0].message.contains("hunter22"));
}

#[test]
fn branching_on_an_environment_name() {
    assert_eq!(
        rules_of(&[("a.ts", "if (process.env.NODE_ENV === \"production\") enable();\n")]),
        ["env-name-branch@1:low"]
    );
    let py = "if os.environ['APP_ENV'] != 'staging': pass\n";
    let jl = "if ENV[\"DEPLOY_ENV\"] == \"prod\" end\n";
    let sh = "if [ \"$APP_ENV\" == \"production\" ]; then :; fi\n";
    let fs = found(&[("a.py", py), ("b.jl", jl), ("c.sh", sh)]);
    let keys: Vec<&str> = fs.iter().map(|f| f.key.as_str()).collect();
    assert_eq!(keys, ["staging", "prod", "production"]);
}

#[test]
fn comparisons_that_are_not_an_environment_branch() {
    let src = "if (mode === 'production') a();\nif (process.env.NODE_ENV === 'productive') b();\nconst s = 'NODE_ENV === \"production\"';\n";
    assert!(found(&[("a.ts", src)]).is_empty());
}

#[test]
fn test_files_are_not_configuration() {
    assert!(found(&[("a.test.ts", "const k = 'http://127.0.0.1:9';\n")]).is_empty());
}

#[test]
fn settings_are_refused() {
    let mut s = Map::new();
    s.insert("ownDomains".into(), json!([]));
    assert_eq!(ConfigInCode.validate(&s), Err("ownDomains: unknown setting".to_owned()));
}
