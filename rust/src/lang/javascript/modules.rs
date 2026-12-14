//! The `modules` capability for JavaScript and TypeScript (see ../modules.rs).
use tree_sitter::Node;

use crate::lang::Captures;
use crate::lang::modules::{Binds, Import, Modules, dotted_path, import_at, inside, strip_any, unquoted};

pub(in crate::lang) static CAP: Option<&Modules> = Some(&Modules {
    query: QUERY,
    read,
    relative,
    rooted: |_| None,
    module_id: Some(module_id),
    // `() => import("./page")` is how a bundler splits code, by design; a
    // count of it would be a count of routes. Not counted until a pilot
    // shows `require` in a function hiding a cycle (#14).
    cycles: true,
    items: false,
    declares: None,
    local: None,
    strings: r"[(string_fragment) (escape_sequence) (regex_pattern)] @text",
    packages: Some(&super::packages::PACKAGES),
    manifest: Some(&super::workspace::MANIFEST),
});

// `import x = require("…")` is TypeScript's alone, so its source is found in
// `read` rather than by a pattern the JavaScript grammar would refuse.
const QUERY: &str = r#"
(import_statement) @import
(export_statement source: (string) @target) @import
(call_expression
  function: [(identifier) (import)] @fn
  arguments: (arguments . (string) @target)
  (#match? @fn "^(require|import)$")) @import
"#;

const EXTENSIONS: &[&str] = &[".tsx", ".ts", ".jsx", ".js", ".mjs", ".cjs", ".mts", ".cts"];

const FUNCTIONS: &[&str] = &[
    "function_declaration",
    "generator_function_declaration",
    "function_expression",
    "generator_function",
    "arrow_function",
    "method_definition",
];

fn read(m: &Captures, text: &str) -> Option<Import> {
    let at = m.get("import")?;
    if let Some(call) = m.get("fn") {
        // A dynamic `import()` is lazy by design; a `require` binds when the
        // code around it runs, which at the top of a module is at load.
        let binds = if call.kind() == "import" || inside(&at, FUNCTIONS) { Binds::Deferred } else { Binds::Load };
        return import_at(&at, unquoted(&m.get("target")?, text), binds);
    }
    let source = m.get("target").or_else(|| source_of(&at))?;
    // `import type` and `export type … from` are erased at compile time.
    let binds = if has_token(&at, "type") { Binds::Erased } else { Binds::Load };
    import_at(&at, unquoted(&source, text), binds)
}

/// An import statement's module: `from "…"`, or TypeScript's `= require("…")`.
fn source_of<'t>(statement: &Node<'t>) -> Option<Node<'t>> {
    if let Some(source) = statement.child_by_field_name("source") {
        return Some(source);
    }
    let mut cursor = statement.walk();
    let clause = statement.named_children(&mut cursor).find(|c| c.kind() == "import_require_clause")?;
    clause.child_by_field_name("source")
}

fn has_token(node: &Node, kind: &str) -> bool {
    let mut cursor = node.walk();
    node.children(&mut cursor).any(|c| !c.is_named() && c.kind() == kind)
}

fn relative(target: &str, from: &str) -> Option<String> {
    dotted_path(target, from).map(|path| module_id(&path))
}

fn module_id(path: &str) -> String {
    let bare = strip_any(path, EXTENSIONS);
    bare.strip_suffix("/index").unwrap_or(bare).to_owned()
}
