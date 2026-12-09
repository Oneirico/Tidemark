use serde_json::json;

use super::*;
use crate::checks::test_count::harness::{findings, outputs};

/// `file:line:rule:key`, sorted.
fn found(settings: Json, files: &[(&str, &str)]) -> Vec<String> {
    let mut out: Vec<String> = findings(&Literals, settings, files)
        .iter()
        .map(|f| format!("{}:{}:{}:{}", f.file, f.line, f.rule, f.key))
        .collect();
    out.sort();
    out
}

const PY: &str = "def guard(t):\n    if not t:\n        raise Refused('tenant  is required here')\n";
const TS: &str = "export function guard(t?: string) {\n  if (!t) throw new Refused(\"tenant is required here\");\n}\n";
const RS: &str = "pub fn guard(t: Option<&str>) -> Result<&str, &str> {\n    t.ok_or(\"tenant is required here\")\n}\n";

#[test]
fn a_message_written_in_three_files_is_reported_at_every_copy_keyed_by_its_words() {
    let all = findings(&Literals, json!({}), &[("app/guard.py", PY), ("web/guard.ts", TS), ("core/guard.rs", RS)]);
    let mut keys: Vec<String> = all.iter().map(|f| format!("{}:{}:{}:{}", f.file, f.line, f.rule, f.key)).collect();
    keys.sort();
    // Quote style and a doubled space do not make a second literal.
    assert_eq!(
        keys,
        [
            "app/guard.py:3:repeated-string:\"tenant is required here\"",
            "core/guard.rs:2:repeated-string:\"tenant is required here\"",
            "web/guard.ts:2:repeated-string:\"tenant is required here\"",
        ]
    );
    let first = &all[0];
    assert_eq!(first.severity, Severity::Low);
    assert!(first.advisory, "report-only without a ceiling");
    assert!(first.message.contains("written by hand in 3 files"), "{}", first.message);
    assert!(first.message.contains("name it once"), "{}", first.message);
}

#[test]
fn the_same_message_in_two_files_or_in_tests_passes() {
    assert!(found(json!({}), &[("app/guard.py", PY), ("web/guard.ts", TS)]).is_empty());
    // A test file's copy is a fixture, not a third spelling of the rule.
    assert!(found(json!({}), &[("app/guard.py", PY), ("web/guard.ts", TS), ("tests/test_guard.py", PY)]).is_empty());
}

#[test]
fn short_strings_log_messages_and_interpolations_in_many_files_pass() {
    let py = "def f(x):\n    logger.error('could not reach the store')\n    s = f'{x} could not be reached'\n    return 'not found'\n";
    let files = [("a/one.py", py), ("b/two.py", py), ("c/three.py", py)];
    assert!(found(json!({}), &files).is_empty());
    // Two words are a vocabulary by default, a rule where a repository says so.
    assert_eq!(found(json!({ "minWords": 2 }), &files).len(), 3);
}

#[test]
fn a_style_measure_in_many_files_is_not_a_rule() {
    let ts = "export const box = { padding: \"4px 8px 4px 8px\", flex: \"0 0 auto\", color: '#fff', margin: 2 };\nel.style.padding = \"4px 8px 4px 8px\";\n";
    assert!(found(json!({}), &[("a/one.ts", ts), ("b/two.ts", ts), ("c/three.ts", ts)]).is_empty());
}

#[test]
fn a_refusal_payload_is_one_literal_whatever_its_key_order_or_language() {
    let py = "def refuse():\n    return {\"error\": \"no_tenant\", \"items\": [], \"more\": [], \"done\": True}\n";
    let ts = "export const refuse = () => ({ done: true, more: [], error: 'no_tenant', items: [] });\n";
    let js = "module.exports = { refusal: { items: [], more: [], done: true, error: \"no_tenant\" } };\n";
    let key = "{\"done\": true, \"error\": \"no_tenant\", \"items\": [], \"more\": []}";
    assert_eq!(
        found(json!({}), &[("api/a.py", py), ("web/b.ts", ts), ("lib/c.js", js)]),
        [
            format!("api/a.py:2:repeated-object:{key}"),
            format!("lib/c.js:1:repeated-object:{key}"),
            format!("web/b.ts:1:repeated-object:{key}"),
        ]
    );
}

#[test]
fn options_and_one_entry_objects_are_not_payloads_but_the_message_in_one_is_a_string() {
    let options = "import fs from 'node:fs';\nfs.rmSync(dir, { recursive: true, force: true });\nfs.readFileSync(p, { encoding: 'utf8' });\n";
    let files = [("a/one.ts", options), ("b/two.ts", options), ("c/three.ts", options)];
    assert!(found(json!({}), &files).is_empty());
    let reply = "def deny(req):\n    req.send(403, {\"error\": \"tenant is required here\"})\n";
    assert_eq!(
        found(json!({}), &[("app/guard.py", PY), ("web/guard.ts", TS), ("app/routes.py", reply)]),
        [
            "app/guard.py:3:repeated-string:\"tenant is required here\"",
            "app/routes.py:2:repeated-string:\"tenant is required here\"",
            "web/guard.ts:2:repeated-string:\"tenant is required here\"",
        ]
    );
}

#[test]
fn each_copy_is_a_finding_so_one_more_in_a_file_raises_its_count() {
    let twice = format!("{PY}def again(t):\n    raise Refused(\"tenant is required here\")\n");
    let keys = found(json!({}), &[("app/guard.py", &twice), ("web/guard.ts", TS), ("core/guard.rs", RS)]);
    assert_eq!(keys.iter().filter(|k| k.starts_with("app/guard.py:")).count(), 2);
    assert_eq!(keys.len(), 4);
}

#[test]
fn a_long_literal_is_keyed_by_its_opening_and_a_hash_of_the_whole() {
    let long = |tail: &str| {
        format!(
            "def f():\n    raise Refused('this rule is spelled out at some length so that the key must be shortened {tail}')\n"
        )
    };
    let (a, b) = (long("here"), long("there"));
    let files = [("a/one.py", a.as_str()), ("b/two.py", a.as_str()), ("c/three.py", a.as_str())];
    let keys = found(json!({}), &files);
    let key = keys[0].split(":repeated-string:").nth(1).unwrap().to_owned();
    // Stable across runs and builds: an adopter's baseline names it.
    assert_eq!(key, "\"this rule is spelled out at some length so that the key… #cceb0d0f5f35cfe0");
    let other = [("a/one.py", b.as_str()), ("b/two.py", b.as_str()), ("c/three.py", b.as_str())];
    let other_key = found(json!({}), &other)[0].split(":repeated-string:").nth(1).unwrap().to_owned();
    assert_ne!(key, other_key, "the same opening, another literal");
    assert!(key.starts_with(&other_key[..other_key.find('…').unwrap()]));
}

#[test]
fn an_allowed_literal_passes_and_an_allowance_needs_its_reason() {
    let files = [("app/guard.py", PY), ("web/guard.ts", TS), ("core/guard.rs", RS)];
    let allow =
        json!({ "allow": [{ "literal": "tenant is required  here", "because": "the wire format's own wording" }] });
    assert!(found(allow, &files).is_empty());
    let errors = |settings: Json| Literals.validate(settings.as_object().unwrap()).unwrap_err();
    assert_eq!(errors(json!({ "allow": [{ "literal": "x" }] })), "allow[0].because: is required");
    assert_eq!(errors(json!({ "allow": [{ "literal": " ", "because": "y" }] })), "allow[0].literal: must not be empty");
    assert_eq!(errors(json!({ "allow": ["x"] })), "allow[0]: must be an object");
    assert_eq!(errors(json!({ "minFiles": 1 })), "minFiles: must be an integer of at least 2");
    assert_eq!(errors(json!({ "minWords": "3" })), "minWords: must be an integer of at least 1");
    assert_eq!(errors(json!({ "words": 3 })), "words: unknown setting");
}

#[test]
fn above_its_ceiling_the_check_gates() {
    let files = [("app/guard.py", PY), ("web/guard.ts", TS), ("core/guard.rs", RS)];
    let advisory = |settings: Json| {
        outputs(&Literals, settings, &files)
            .into_iter()
            .map(|o| match o {
                Output::Finding(f) => f.advisory,
                _ => unreachable!(),
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(advisory(json!({ "ceiling": 3 })), [true; 3]);
    assert_eq!(advisory(json!({ "ceiling": 2 })), [false; 3]);
}
