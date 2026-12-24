//! The `mcp` capability (see caps.rs): the descriptions an MCP server
//! registers for its tools, prompts and resources (`mcp-tools`, #85). Every
//! agent that connects reads them as instructions. The pack knows its SDKs'
//! shapes; the check judges the text.
use tree_sitter::Tree;

/// One description, as written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Described {
    /// `tool`, `prompt` or `resource`.
    pub kind: &'static str,
    /// As registered; the function's name where the SDK takes it from one.
    pub name: String,
    /// A string's contents, its parts joined; a docstring as written.
    pub description: String,
    /// 0-based.
    pub row: usize,
    /// Read from a block comment, each of whose lines may open with a `*`.
    pub starred: bool,
}

pub struct Mcp {
    /// Every description the file registers, in order. Empty for a file that
    /// imports no MCP SDK: a `.tool(…)` elsewhere is someone else's method.
    pub described: fn(&Tree, &str) -> Vec<Described>,
}

/// The kind a registration method names: `tool`, `registerTool`, `add_tool`, `addTool`.
pub fn kind_of(method: &str) -> Option<&'static str> {
    let bare = method.trim_start_matches("register").trim_start_matches("add").trim_start_matches('_');
    let bare = bare.to_ascii_lowercase();
    match bare.as_str() {
        "tool" => Some("tool"),
        "prompt" => Some("prompt"),
        "resource" => Some("resource"),
        _ => None,
    }
}
