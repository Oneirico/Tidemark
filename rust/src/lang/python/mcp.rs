//! The `mcp` capability for Python (see ../mcp.rs): the official SDK (`mcp`,
//! with FastMCP inside it) and `fastmcp`.
//!
//! - `@mcp.tool()`, `@mcp.tool`, `@mcp.prompt(…)`, `@mcp.resource(uri, …)`:
//!   the `description=` given, else the function's docstring;
//! - `mcp.add_tool(fn, description=…)`, `mcp.add_prompt(…)`;
//! - `Tool(name=…, description=…)`, `types.Prompt(…)`: listed by hand to the
//!   low-level server.
use tree_sitter::{Node, Tree};

use super::literals::contents;
use crate::lang::literals::items;
use crate::lang::mcp::{Described, Mcp, kind_of};
use crate::lang::text::each_node;
use crate::lang::text_of;

pub(in crate::lang) static CAP: Option<&Mcp> = Some(&Mcp { described });

fn described(tree: &Tree, text: &str) -> Vec<Described> {
    if !imports_sdk(tree, text) {
        return Vec::new();
    }
    let mut out = Vec::new();
    each_node(tree, |n| match n.kind() {
        "decorated_definition" => out.extend(decorated(n, text)),
        "call" if n.parent().is_none_or(|p| p.kind() != "decorator") => out.extend(called(n, text)),
        _ => {}
    });
    out
}

/// Whether an import names an MCP SDK: `mcp`, `fastmcp`, or a module of either.
fn imports_sdk(tree: &Tree, text: &str) -> bool {
    let mut found = false;
    each_node(tree, |n| {
        if found || !matches!(n.kind(), "import_statement" | "import_from_statement") {
            return;
        }
        let names: Vec<Node> = match n.child_by_field_name("module_name") {
            Some(module) => vec![module],
            None => {
                let mut cursor = n.walk();
                n.children_by_field_name("name", &mut cursor).collect()
            }
        };
        found = names.iter().any(|m| {
            let name = text_of(m, text);
            let root = name.split([' ', '.']).next().unwrap_or_default();
            matches!(root, "mcp" | "fastmcp")
        });
    });
    found
}

/// A function under `@x.tool(…)` and its kin.
fn decorated(node: Node, text: &str) -> Option<Described> {
    let function = node.child_by_field_name("definition").filter(|d| d.kind() == "function_definition")?;
    items(&node).into_iter().filter(|d| d.kind() == "decorator").find_map(|d| {
        let expression = items(&d).into_iter().next()?;
        let (callee, call) = match expression.kind() {
            "call" => (expression.child_by_field_name("function")?, Some(expression)),
            _ => (expression, None),
        };
        let kind = method(callee, text).and_then(kind_of)?;
        let given = call.and_then(|c| keyword(c, "description", text));
        let (row, description) = match given {
            Some((node, value)) => (node.start_position().row, value),
            None => {
                let doc = docstring(function)?;
                (doc.start_position().row, contents(doc, text)?)
            }
        };
        let name = call.and_then(|c| keyword(c, "name", text)).map(|(_, n)| n);
        let name = name.or_else(|| function.child_by_field_name("name").map(|n| text_of(&n, text).to_owned()));
        Some(Described { kind, name: name.unwrap_or_default(), description, row, starred: false })
    })
}

/// `x.add_tool(fn, description=…)`, `Tool(name=…, description=…)`.
fn called(call: Node, text: &str) -> Option<Described> {
    let callee = call.child_by_field_name("function")?;
    let kind = match callee.kind() {
        "attribute" => method(callee, text).filter(|m| m.starts_with("add_")).and_then(kind_of),
        _ => None,
    };
    let last = text_of(&callee, text).rsplit('.').next().unwrap_or_default();
    let listed = match last {
        "Tool" => Some("tool"),
        "Prompt" => Some("prompt"),
        _ => None,
    };
    let kind = kind.or(listed)?;
    let (node, description) = keyword(call, "description", text)?;
    let first = call.child_by_field_name("arguments").and_then(|a| items(&a).into_iter().next());
    let positional = first.filter(|f| f.kind() == "identifier").map(|f| text_of(&f, text).to_owned());
    let name = keyword(call, "name", text).map(|(_, n)| n).or(positional);
    Some(Described {
        kind,
        name: name.unwrap_or_default(),
        description,
        row: node.start_position().row,
        starred: false,
    })
}

/// The attribute a callee names: `tool` of `mcp.tool`.
fn method<'s>(callee: Node, text: &'s str) -> Option<&'s str> {
    (callee.kind() == "attribute").then(|| callee.child_by_field_name("attribute").map(|a| text_of(&a, text)))?
}

/// The string given as `name=` in `call`, with its node.
fn keyword<'t>(call: Node<'t>, name: &str, text: &str) -> Option<(Node<'t>, String)> {
    let args = call.child_by_field_name("arguments")?;
    items(&args).into_iter().filter(|a| a.kind() == "keyword_argument").find_map(|a| {
        let key = a.child_by_field_name("name")?;
        let value = a.child_by_field_name("value")?;
        let string = matches!(value.kind(), "string" | "concatenated_string");
        (text_of(&key, text) == name && string).then(|| contents(value, text).map(|s| (value, s)))?
    })
}

/// The string that opens the function's body.
fn docstring(function: Node) -> Option<Node> {
    let body = function.child_by_field_name("body")?;
    let first = items(&body).into_iter().next().filter(|s| s.kind() == "expression_statement")?;
    items(&first).into_iter().next().filter(|s| s.kind() == "string")
}
