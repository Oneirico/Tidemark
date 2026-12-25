//! The `mcp` capability for JavaScript and TypeScript (see ../mcp.rs): the
//! official SDK (`@modelcontextprotocol/sdk`) and `fastmcp`.
//!
//! - `server.tool(name, "description", …)`, `server.prompt(…)`: a string second;
//! - `registerTool(name, { description }, …)`, `registerPrompt`,
//!   `registerResource(name, uri, { description }, …)`, `resource(…)`, and
//!   `addTool({ name, description, … })`: an object's `description`;
//! - `{ name, description, inputSchema }`: a tool listed by hand to the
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
        "call_expression" => out.extend(registered(n, text)),
        "object" => out.extend(listed(n, text)),
        _ => {}
    });
    out
}

/// Whether an `import`, `export … from` or `require` names an MCP SDK.
fn imports_sdk(tree: &Tree, text: &str) -> bool {
    loaded(tree, text).iter().any(|s| s.starts_with("@modelcontextprotocol/") || s.split('/').next() == Some("fastmcp"))
}

/// What every `import`, `export … from` and `require` of the file names.
pub(super) fn loaded(tree: &Tree, text: &str) -> Vec<String> {
    let mut out = Vec::new();
    each_node(tree, |n| {
        if n.kind() != "string" {
            return;
        }
        let Some(parent) = n.parent() else { return };
        let loads = match parent.kind() {
            "import_statement" | "export_statement" => true,
            "arguments" => parent
                .parent()
                .and_then(|c| c.child_by_field_name("function"))
                .is_some_and(|f| matches!(text_of(&f, text), "require" | "import")),
            _ => false,
        };
        if loads {
            out.extend(contents(n, text));
        }
    });
    out
}

/// `x.tool(…)`, `x.registerTool(…)`, `x.addTool(…)` and their kin.
fn registered(call: Node, text: &str) -> Option<Described> {
    let callee = call.child_by_field_name("function").filter(|f| f.kind() == "member_expression")?;
    let method = callee.child_by_field_name("property").map(|p| text_of(&p, text))?;
    let kind = kind_of(method)?;
    let args = call.child_by_field_name("arguments").map(|a| items(&a)).unwrap_or_default();
    let object = args.iter().find(|a| a.kind() == "object");
    let name = args.first().and_then(|a| string(*a, text)).or_else(|| object.and_then(|o| field(*o, "name", text)));
    // Only `tool` and `prompt` take the description as a bare second string:
    // `resource`'s second is its URI.
    let bare = matches!(method, "tool" | "prompt").then(|| args.get(1).filter(|a| is_string(a))).flatten();
    let (node, description) = match bare {
        Some(node) => (*node, string(*node, text)?),
        None => {
            let pair = pair(*object?, "description", text)?;
            (pair, string(pair, text)?)
        }
    };
    Some(Described {
        kind,
        name: name.unwrap_or_default(),
        description,
        row: node.start_position().row,
        starred: false,
    })
}

/// `{ name: "…", description: "…", inputSchema: … }`.
fn listed(object: Node, text: &str) -> Option<Described> {
    pair(object, "inputSchema", text)?;
    let node = pair(object, "description", text)?;
    Some(Described {
        kind: "tool",
        name: field(object, "name", text)?,
        description: string(node, text)?,
        row: node.start_position().row,
        starred: false,
    })
}

/// The value of `object`'s pair keyed `key`.
pub(super) fn pair<'t>(object: Node<'t>, key: &str, text: &str) -> Option<Node<'t>> {
    items(&object).into_iter().filter(|p| p.kind() == "pair").find_map(|p| {
        let k = p.child_by_field_name("key")?;
        let named = match k.kind() {
            "property_identifier" => text_of(&k, text) == key,
            "string" => contents(k, text).as_deref() == Some(key),
            _ => false,
        };
        if named { p.child_by_field_name("value") } else { None }
    })
}

fn field(object: Node, key: &str, text: &str) -> Option<String> {
    pair(object, key, text).and_then(|v| string(v, text))
}

fn is_string(node: &Node) -> bool {
    matches!(node.kind(), "string" | "template_string" | "binary_expression" | "parenthesized_expression")
}

/// A string literal's contents, `"a" + "b"` joined; none for anything computed.
fn string(node: Node, text: &str) -> Option<String> {
    match node.kind() {
        "string" | "template_string" => contents(node, text),
        "parenthesized_expression" => string(*items(&node).first()?, text),
        "binary_expression" => {
            let op = node.child_by_field_name("operator").map(|o| text_of(&o, text))?;
            let left = string(node.child_by_field_name("left")?, text)?;
            let right = string(node.child_by_field_name("right")?, text)?;
            (op == "+").then(|| left + &right)
        }
        _ => None,
    }
}
