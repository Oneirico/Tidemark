//! What an agent settings file asks to run and to allow, whatever agent wrote
//! it: the shapes are read wherever they appear, so one reader serves Claude
//! Code's settings and every `mcpServers` / `servers` file.
use serde_json::Value;

use super::shell::Command;

pub enum Item {
    /// A shell command line: a hook, a status line.
    Command { text: String, cwd: Option<String> },
    /// An MCP server's program and arguments, one word each.
    Server { name: String, words: Vec<String>, cwd: Option<String> },
    /// A line of a script a skill bundles: what it downloads and runs.
    Bundled(String),
    /// A command over several lines, the first line of its text the file's
    /// `first`: a skill's to run from `dir`, or, with none, a bundled script's.
    /// Its lines are items too: what one of them says alone is found there.
    Wrapped { command: Command, first: u32, dir: Option<String> },
    /// A command line a skill tells an agent to run: a script it names is
    /// found from the skill's folder `dir` or from the root.
    Skill { text: String, dir: String },
    /// An entry of `permissions.allow`, or of a skill's or sub-agent's tools.
    Allow(String),
    /// `permissions.defaultMode`.
    Mode(String),
}

/// The items of `text`; none when it is not JSON, even with comments and
/// trailing commas (VS Code's files are JSONC): the agent cannot read it either.
pub fn items(text: &str) -> Vec<Item> {
    let Ok(root) = serde_json::from_str::<Value>(&relaxed(text)) else { return Vec::new() };
    let mut out = Vec::new();
    if let Some(hooks) = root.get("hooks") {
        commands(hooks, &mut out);
    }
    if let Some(line) = root.get("statusLine") {
        commands(line, &mut out);
    }
    if let Some(permissions) = root.get("permissions") {
        let allow = permissions.get("allow").and_then(Value::as_array).into_iter().flatten();
        out.extend(allow.filter_map(Value::as_str).map(|s| Item::Allow(s.to_owned())));
        let mode = permissions.get("defaultMode").and_then(Value::as_str);
        out.extend(mode.map(|m| Item::Mode(m.to_owned())));
    }
    for key in ["mcpServers", "servers"] {
        let servers = root.get(key).and_then(Value::as_object).into_iter().flatten();
        out.extend(servers.filter_map(|(name, s)| server(name, s)));
    }
    out
}

/// Every `command` string under `value`: hooks nest by event, matcher and list.
fn commands(value: &Value, out: &mut Vec<Item>) {
    match value {
        Value::Object(map) => {
            if let Some(text) = map.get("command").and_then(Value::as_str) {
                out.push(Item::Command { text: text.to_owned(), cwd: None });
            }
            map.values().for_each(|v| commands(v, out));
        }
        Value::Array(list) => list.iter().for_each(|v| commands(v, out)),
        _ => {}
    }
}

fn server(name: &str, value: &Value) -> Option<Item> {
    let program = value.get("command").and_then(Value::as_str)?;
    let args = value.get("args").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str);
    let words = std::iter::once(program).chain(args).map(str::to_owned).collect();
    let cwd = value.get("cwd").and_then(Value::as_str).map(str::to_owned);
    Some(Item::Server { name: name.to_owned(), words, cwd })
}

/// `text` with `//` and `/* */` comments and trailing commas blanked, outside
/// strings: JSON with comments read as JSON.
fn relaxed(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut in_string = false;
    while let Some(c) = chars.next() {
        if in_string {
            out.push(c);
            if c == '\\' {
                out.extend(chars.next());
            }
            in_string = c != '"';
            continue;
        }
        match (c, chars.peek()) {
            ('/', Some('/')) => while chars.next_if(|n| *n != '\n').is_some() {},
            ('/', Some('*')) => {
                chars.next();
                let mut last = ' ';
                for n in chars.by_ref() {
                    if last == '*' && n == '/' {
                        break;
                    }
                    last = n;
                }
            }
            _ => {
                in_string = c == '"';
                out.push(c);
            }
        }
    }
    trailing_commas(&out)
}

/// Drops a `,` whose next non-space character closes an object or a list.
/// Strings are already safe to skip: a `,` inside one is followed by more text.
fn trailing_commas(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_string = false;
    let mut escaped = false;
    for (i, c) in text.char_indices() {
        if in_string {
            in_string = escaped || c != '"';
            escaped = !escaped && c == '\\';
        } else if c == '"' {
            in_string = true;
        } else if c == ',' && closes(text.get(i + 1..).unwrap_or_default()) {
            continue;
        }
        out.push(c);
    }
    out
}

fn closes(rest: &str) -> bool {
    matches!(rest.trim_start().chars().next(), Some('}' | ']'))
}
