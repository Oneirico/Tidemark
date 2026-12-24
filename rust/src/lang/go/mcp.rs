//! The `mcp` capability for Go (see ../mcp.rs): the official SDK
//! (`github.com/modelcontextprotocol/go-sdk/mcp`) and the community one
//! (`github.com/mark3labs/mcp-go/mcp`), as their READMEs and pkg.go.dev
//! register a tool.
//!
//! - official: `mcp.AddTool(server, &mcp.Tool{Name: …, Description: …}, h)`,
//!   `server.AddPrompt(&mcp.Prompt{…}, h)`, `AddResource(&mcp.Resource{…})`,
//!   `AddResourceTemplate(&mcp.ResourceTemplate{…})`: the literal's
//!   `Description`, wherever the literal is built;
//! - community: `mcp.NewTool(name, mcp.WithDescription(d), …)`,
//!   `NewPrompt(name, WithPromptDescription(d))`, `NewResource(uri, name,
//!   WithResourceDescription(d))`, `NewResourceTemplate(uri, name,
//!   WithTemplateDescription(d))`, and `NewToolWithRawSchema(name, d, schema)`.
//!
//! Only through the name the file imports the SDK under (`mcp`, or its
//! alias): another package's `Tool{Description: …}` is someone else's type. A
//! parameter's description (`mcp.Description(d)`) is not read, as the other
//! packs read none.
use tree_sitter::{Node, Tree};

use super::literals::{STRINGS, contents};
use crate::lang::literals::items;
use crate::lang::mcp::{Described, Mcp};
use crate::lang::text::each_node;
use crate::lang::text_of;

pub(in crate::lang) static CAP: Option<&Mcp> = Some(&Mcp { described });

const SDKS: &[&str] = &["github.com/modelcontextprotocol/go-sdk/", "github.com/mark3labs/mcp-go/"];

/// The literal types, and the kind each registers.
const TYPES: &[(&str, &str)] =
    &[("Tool", "tool"), ("Prompt", "prompt"), ("Resource", "resource"), ("ResourceTemplate", "resource")];

/// The constructors: the kind, how many arguments come before the options,
/// where the name is, and the option that carries the description.
const CONSTRUCTORS: &[(&str, &str, usize, &str)] = &[
    ("NewTool", "tool", 0, "WithDescription"),
    ("NewPrompt", "prompt", 0, "WithPromptDescription"),
    ("NewResource", "resource", 1, "WithResourceDescription"),
    ("NewResourceTemplate", "resource", 1, "WithTemplateDescription"),
];

fn described(tree: &Tree, text: &str) -> Vec<Described> {
    let names = sdk_names(tree, text);
    if names.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    each_node(tree, |n| match n.kind() {
        "composite_literal" => out.extend(literal(n, text, &names)),
        "call_expression" => out.extend(constructed(n, text, &names)),
        _ => {}
    });
    out
}

/// The names the file imports an SDK's `mcp` package under: its alias, else
/// `mcp`. A blank or dot import binds no name to read through.
fn sdk_names<'s>(tree: &Tree, text: &'s str) -> Vec<&'s str> {
    let mut out = Vec::new();
    each_node(tree, |n| {
        if n.kind() != "import_spec" {
            return;
        }
        let Some(path) = n.child_by_field_name("path").and_then(|p| contents(&p, text)) else { return };
        let sdk = SDKS.iter().any(|s| path.starts_with(s)) && path.rsplit('/').next() == Some("mcp");
        match n.child_by_field_name("name") {
            Some(alias) if sdk && alias.kind() == "package_identifier" => out.push(text_of(&alias, text)),
            None if sdk => out.push("mcp"),
            _ => {}
        }
    });
    out
}

/// `pkg.Name` where `pkg` is one of `names`: the name.
fn qualified<'s>(node: Node, text: &'s str, names: &[&str]) -> Option<&'s str> {
    let (package, name) = match node.kind() {
        "qualified_type" => (node.child_by_field_name("package")?, node.child_by_field_name("name")?),
        "selector_expression" => (node.child_by_field_name("operand")?, node.child_by_field_name("field")?),
        _ => return None,
    };
    names.contains(&text_of(&package, text)).then(|| text_of(&name, text))
}

/// `mcp.Tool{Name: "x", Description: "…"}`.
fn literal(node: Node, text: &str, names: &[&str]) -> Option<Described> {
    let type_name = qualified(node.child_by_field_name("type")?, text, names)?;
    let kind = TYPES.iter().find(|(t, _)| *t == type_name).map(|(_, k)| *k)?;
    let body = node.child_by_field_name("body")?;
    let field = |want: &str| {
        items(&body).into_iter().filter(|e| e.kind() == "keyed_element").find_map(|e| {
            let key = e.child_by_field_name("key").and_then(|k| items(&k).into_iter().next())?;
            let value = e.child_by_field_name("value").and_then(|v| items(&v).into_iter().next())?;
            (text_of(&key, text) == want).then_some(value)
        })
    };
    let value = field("Description")?;
    let description = string(value, text)?;
    let name = field("Name").and_then(|n| string(n, text)).unwrap_or_default();
    Some(Described { kind, name, description, row: value.start_position().row, starred: false })
}

/// `mcp.NewTool("x", mcp.WithDescription("…"), …)` and kin.
fn constructed(call: Node, text: &str, names: &[&str]) -> Option<Described> {
    let callee = qualified(call.child_by_field_name("function")?, text, names)?;
    let args = items(&call.child_by_field_name("arguments")?);
    if callee == "NewToolWithRawSchema" {
        let value = *args.get(1)?;
        let name = args.first().and_then(|n| string(*n, text)).unwrap_or_default();
        return Some(Described {
            kind: "tool",
            name,
            description: string(value, text)?,
            row: value.start_position().row,
            starred: false,
        });
    }
    let (_, kind, before, option) = CONSTRUCTORS.iter().find(|(c, ..)| *c == callee)?;
    let name = args.get(*before).and_then(|n| string(*n, text)).unwrap_or_default();
    let value = args.iter().skip(before + 1).find_map(|a| {
        let function = a.child_by_field_name("function").filter(|_| a.kind() == "call_expression")?;
        if qualified(function, text, names)? != *option {
            return None;
        }
        items(&a.child_by_field_name("arguments")?).into_iter().next()
    })?;
    Some(Described { kind, name, description: string(value, text)?, row: value.start_position().row, starred: false })
}

/// A string literal, or literals joined with `+`; anything else is not read.
fn string(node: Node, text: &str) -> Option<String> {
    match node.kind() {
        kind if STRINGS.contains(&kind) => contents(&node, text),
        "parenthesized_expression" => string(items(&node).into_iter().next()?, text),
        "binary_expression" => {
            node.child_by_field_name("operator").filter(|o| o.kind() == "+")?;
            let left = string(node.child_by_field_name("left")?, text)?;
            Some(left + &string(node.child_by_field_name("right")?, text)?)
        }
        _ => None,
    }
}
