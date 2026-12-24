//! `tidemark mcp` (#44): a Model Context Protocol server on stdin and stdout,
//! so any agent that speaks MCP can ask Tidemark, not only those with hooks.
//!
//! stdio only: the binary reaches no network, so there is no HTTP transport.
//! JSON-RPC 2.0, one message per line, written here on `serde_json` alone
//! rather than an SDK (ADR-0003 §2.4). Two tools, in `tools.rs`: `check`
//! (these files, or the whole tree, against the mark) and `explain` (what a
//! check looks for, and what it finds in one file).
//!
//! Nothing the client sends ends the server but the end of its input: a line
//! that is not JSON, not a request, or asks for what is not here gets a
//! JSON-RPC error and the next line is read. A gate that crashes has not
//! answered. Logs, if any, go to stderr; stdout carries only messages.
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde_json::{Value, json};

use super::help::{asks_help, unknown_option};
use super::{VERSION, said};

mod tools;

const USAGE: &str = "\
tidemark mcp [--root <dir>]

  A Model Context Protocol server on stdin and stdout: an MCP client starts
  it and speaks JSON-RPC, one message per line. Tools: `check` (these files,
  or the whole tree, against the mark) and `explain` (what a check looks for,
  and what it finds in one file). It only reads, and reaches no network.

Exit: 0 the input ended · 1 the output failed · 2 usage error.
";

/// The protocol versions this server speaks, newest first: a client asking
/// for one of them gets it, any other the newest (the spec's negotiation).
const PROTOCOL_VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];

const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
pub(super) const INVALID_PARAMS: i64 = -32602;

/// A JSON-RPC error: its code and message.
pub(super) type Failure = (i64, String);

fn error(id: Value, (code, message): Failure) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

fn initialize(params: &Value) -> Value {
    let asked = params.get("protocolVersion").and_then(Value::as_str);
    let version = PROTOCOL_VERSIONS.iter().find(|v| Some(**v) == asked).unwrap_or(&PROTOCOL_VERSIONS[0]);
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": {} },
        "serverInfo": { "name": "tidemark", "version": VERSION },
        "instructions": "Tidemark is this repository's quality gate. Call `check` with the files you changed \
            before saying you are done; a finding above the mark is yours to fix. `explain` says what a check wants.",
    })
}

fn dispatch(method: &str, params: &Value, root: &Path) -> Result<Value, Failure> {
    match method {
        "initialize" => Ok(initialize(params)),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tools::list() })),
        "tools/call" => tools::call(params, root),
        m => Err((METHOD_NOT_FOUND, format!("method not found: {m}"))),
    }
}

/// The answer to one line, if it wants one: a notification, or a response
/// the client sends us, wants none.
pub(super) fn handle(line: &[u8], root: &Path) -> Option<Value> {
    let parsed = std::str::from_utf8(line).ok().and_then(|t| serde_json::from_str::<Value>(t).ok());
    let Some(message) = parsed else {
        return Some(error(Value::Null, (PARSE_ERROR, "parse error: not a JSON value".to_owned())));
    };
    let invalid = |why: &str| Some(error(Value::Null, (INVALID_REQUEST, format!("invalid request: {why}"))));
    let Some(obj) = message.as_object() else {
        return invalid("one JSON-RPC object per line");
    };
    let id = obj.get("id").cloned();
    if id.as_ref().is_some_and(|v| !(v.is_string() || v.is_number())) {
        return invalid("id must be a string or a number");
    }
    if obj.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return invalid("jsonrpc must be \"2.0\"");
    }
    let Some(method) = obj.get("method").and_then(Value::as_str) else {
        // A response to a request we never send, or nothing at all.
        let response = obj.contains_key("result") || obj.contains_key("error");
        return if response { None } else { invalid("no method") };
    };
    let id = id?; // a notification: `notifications/initialized` and the like
    let params = obj.get("params").cloned().unwrap_or(Value::Null);
    Some(match dispatch(method, &params, root) {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err(failure) => error(id, failure),
    })
}

/// Read lines until the input ends, answering each.
fn serve(mut input: impl BufRead, mut output: impl Write, root: &Path) -> std::io::Result<()> {
    let mut line = Vec::new();
    loop {
        line.clear();
        if input.read_until(b'\n', &mut line)? == 0 {
            return Ok(());
        }
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        if let Some(reply) = handle(&line, root) {
            writeln!(output, "{reply}")?;
            output.flush()?;
        }
    }
}

pub(super) fn main(argv: &[String], cwd: &Path) -> ExitCode {
    if asks_help(argv, "--root") {
        return said(USAGE);
    }
    let root = match argv {
        [] => cwd.to_path_buf(),
        [flag, dir] if flag == "--root" => cwd.join(dir),
        [flag, ..] if flag.starts_with('-') && flag != "--root" => {
            eprintln!("tidemark: {}", unknown_option(flag, &["--root", "--help"], "tidemark mcp --help"));
            return ExitCode::from(2);
        }
        _ => {
            eprintln!("tidemark mcp: takes only --root <dir>; an MCP client starts it and speaks on stdin");
            return ExitCode::from(2);
        }
    };
    let root: PathBuf = root;
    match serve(std::io::stdin().lock(), std::io::stdout().lock(), &root) {
        Ok(()) => ExitCode::from(0),
        Err(e) => {
            eprintln!("tidemark mcp: {e}");
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod tests;
