use std::path::PathBuf;

use serde_json::{Value, json};

use super::*;

struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A repository of two files, one that does not parse; not a git repository,
/// so the run reads every file and judges against no baseline.
fn repo() -> Dir {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let root = std::env::temp_dir().join(format!("tidemark-mcp-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("ok.js"), "export const a = 1;\n").unwrap();
    std::fs::write(root.join("bad.js"), "function (\n").unwrap();
    Dir(root)
}

fn ask(d: &Dir, message: &Value) -> Value {
    handle(message.to_string().as_bytes(), &d.0).expect("a request is answered")
}

fn call(d: &Dir, id: u32, name: &str, arguments: Value) -> Value {
    ask(
        d,
        &json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": { "name": name, "arguments": arguments } }),
    )
}

fn text_of(reply: &Value) -> (String, bool) {
    let result = &reply["result"];
    (result["content"][0]["text"].as_str().unwrap_or_default().to_owned(), result["isError"].as_bool().unwrap_or(true))
}

#[test]
fn initialize_agrees_a_version_and_offers_tools() {
    let d = repo();
    let r = ask(
        &d,
        &json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-03-26", "capabilities": {}, "clientInfo": { "name": "c", "version": "1" } } }),
    );
    assert_eq!(r["id"], 1);
    assert_eq!(r["result"]["protocolVersion"], "2025-03-26");
    assert_eq!(r["result"]["serverInfo"]["name"], "tidemark");
    assert_eq!(r["result"]["capabilities"], json!({ "tools": {} }));
    let newer = ask(
        &d,
        &json!({ "jsonrpc": "2.0", "id": "a", "method": "initialize", "params": { "protocolVersion": "2099-01-01" } }),
    );
    assert_eq!(
        (newer["id"].as_str(), newer["result"]["protocolVersion"].as_str()),
        (Some("a"), Some(PROTOCOL_VERSIONS[0]))
    );
    assert_eq!(handle(br#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#, &d.0), None);
    assert_eq!(ask(&d, &json!({ "jsonrpc": "2.0", "id": 2, "method": "ping" }))["result"], json!({}));
    let tools = ask(&d, &json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/list" }));
    let names: Vec<&str> =
        tools["result"]["tools"].as_array().unwrap().iter().filter_map(|t| t["name"].as_str()).collect();
    assert_eq!(names, ["check", "explain"]);
}

#[test]
fn check_names_what_is_above_the_mark_in_the_files_given_and_not_in_others() {
    let d = repo();
    let (text, is_error) = text_of(&call(&d, 1, "check", json!({ "files": ["bad.js"] })));
    assert!(!is_error && text.contains("bad.js") && text.contains("parse/syntax"), "{text}");
    let (text, is_error) = text_of(&call(&d, 2, "check", json!({ "files": ["./ok.js"] })));
    assert!(!is_error && text.starts_with("tidemark: clean"), "{text}");
    let (text, _) = text_of(&call(&d, 3, "check", json!({ "files": ["bad.js"], "format": "json" })));
    let report: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(report["totals"]["new"], 1, "{report}");
}

#[test]
fn check_without_files_runs_the_whole_tree() {
    let d = repo();
    let (text, is_error) = text_of(&call(&d, 1, "check", json!({})));
    assert!(!is_error && text.contains("bad.js"), "{text}");
}

#[test]
fn tidemark_failing_to_run_is_a_result_the_agent_reads_not_a_crash() {
    let d = repo();
    std::fs::create_dir_all(d.0.join(".tidemark")).unwrap();
    std::fs::write(d.0.join(".tidemark/config.json"), "{ not json").unwrap();
    let (text, is_error) = text_of(&call(&d, 1, "check", json!({ "files": ["ok.js"] })));
    assert!(is_error && text.starts_with("tidemark: .tidemark/config.json"), "{text}");
    let (text, is_error) = text_of(&call(&d, 2, "check", json!({ "base": "no-such-branch" })));
    assert!(is_error && !text.is_empty());
}

#[test]
fn explain_says_what_a_check_wants_and_what_it_finds_in_a_file() {
    let d = repo();
    let (text, is_error) = text_of(&call(&d, 1, "explain", json!({ "check": "parse/syntax" })));
    assert!(!is_error && text.starts_with("parse — Files that do not parse\n"), "{text}");
    let (text, _) = text_of(&call(&d, 2, "explain", json!({ "check": "parse", "file": "bad.js" })));
    assert!(text.contains("bad.js") && text.contains("[parse/syntax]"), "{text}");
    assert!(text_of(&call(&d, 4, "explain", json!({ "check": "size" }))).0.contains("(default 400)"));
    let (text, is_error) = text_of(&call(&d, 5, "explain", json!({ "check": "sarif:ruff/F401", "file": "ok.js" })));
    assert!(!is_error && text.contains("not a check this server runs on one file"), "{text}");
    let whole = crate::checks::all().iter().find(|c| !c.per_file()).map(|c| c.id()).unwrap();
    let (text, _) = text_of(&call(&d, 3, "explain", json!({ "check": whole, "file": "ok.js" })));
    assert!(text.contains("reads the whole repository"), "{text}");
}

#[test]
fn a_line_that_is_not_a_request_gets_an_error_and_the_server_reads_on() {
    let d = repo();
    let code = |line: &[u8]| handle(line, &d.0).map(|r| (r["id"].clone(), r["error"]["code"].clone()));
    assert_eq!(code(b"{ not json"), Some((Value::Null, json!(-32700))));
    assert_eq!(code(b"\xff\xfe"), Some((Value::Null, json!(-32700))));
    assert_eq!(code(br#"[{"jsonrpc":"2.0","id":1,"method":"ping"}]"#), Some((Value::Null, json!(-32600))));
    assert_eq!(code(br#"{"jsonrpc":"1.0","id":1,"method":"ping"}"#), Some((Value::Null, json!(-32600))));
    assert_eq!(code(br#"{"jsonrpc":"2.0","id":{},"method":"ping"}"#), Some((Value::Null, json!(-32600))));
    assert_eq!(code(br#"{"jsonrpc":"2.0","id":1}"#), Some((Value::Null, json!(-32600))));
    assert_eq!(code(br#"{"jsonrpc":"2.0","id":7,"method":"resources/list"}"#), Some((json!(7), json!(-32601))));
    assert_eq!(code(br#"{"jsonrpc":"2.0","id":1,"result":{}}"#), None, "a response wants no answer");
    assert_eq!(code(br#"{"jsonrpc":"2.0","method":"nothing/here"}"#), None, "nor does a notification");
}

#[test]
fn a_malformed_tool_call_is_invalid_params_with_the_reason() {
    let d = repo();
    let bad = |params: Value| {
        let r = ask(&d, &json!({ "jsonrpc": "2.0", "id": 9, "method": "tools/call", "params": params }));
        assert_eq!((r["id"].as_u64(), r["error"]["code"].as_i64()), (Some(9), Some(-32602)), "{r}");
        r["error"]["message"].as_str().unwrap_or_default().to_owned()
    };
    assert_eq!(bad(json!({})), "tools/call needs a name");
    assert_eq!(bad(json!({ "name": "lint" })), "unknown tool: lint");
    assert_eq!(bad(json!({ "name": "check", "arguments": [] })), "arguments must be an object");
    assert_eq!(bad(json!({ "name": "check", "arguments": { "fast": true } })), "unknown argument: fast");
    assert_eq!(bad(json!({ "name": "check", "arguments": { "files": "a.js" } })), "files must be a list of paths");
    assert_eq!(bad(json!({ "name": "check", "arguments": { "files": [3] } })), "files must be a list of paths");
    assert!(bad(json!({ "name": "check", "arguments": { "files": [] } })).starts_with("files is empty"));
    assert!(
        bad(json!({ "name": "check", "arguments": { "files": ["a.js"], "base": "main" } }))
            .starts_with("give files or base")
    );
    assert_eq!(bad(json!({ "name": "check", "arguments": { "format": "sarif" } })), "format must be text or json");
    for outside in ["../x.js", "/etc/passwd", "a/../../b", "", ".", "a\\b"] {
        let m = bad(json!({ "name": "check", "arguments": { "files": [outside] } }));
        assert!(m.contains("not a path inside the repository") || m.contains("non-empty"), "{outside}: {m}");
    }
    assert!(bad(json!({ "name": "explain", "arguments": {} })).starts_with("explain needs check"));
    assert!(bad(json!({ "name": "explain", "arguments": { "check": "nope" } })).starts_with("no check \"nope\""));
}

#[test]
fn serve_answers_line_by_line_until_the_input_ends() {
    let d = repo();
    let input = b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}\n\ngarbage\n{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"ping\"}";
    let mut out = Vec::new();
    serve(&input[..], &mut out, &d.0).unwrap();
    let lines: Vec<Value> = String::from_utf8(out).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(lines.len(), 3, "{lines:?}");
    assert_eq!(
        (lines[0]["id"].as_u64(), lines[1]["error"]["code"].as_i64(), lines[2]["id"].as_u64()),
        (Some(1), Some(-32700), Some(2))
    );
}
