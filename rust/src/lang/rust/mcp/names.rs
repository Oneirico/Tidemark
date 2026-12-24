//! Which paths of a file lead to `rmcp`: what its `use` declarations bind,
//! aliases and groups included, and what a glob brings in.
use tree_sitter::{Node, Tree};

use crate::lang::rust::modules::{clean, is_use_leaf, use_target};
use crate::lang::rust::text::in_test;
use crate::lang::text::each_node;
use crate::lang::text_of;

/// The crates: `rmcp` re-exports the macros of `rmcp_macros`.
const CRATES: &[&str] = &["rmcp", "rmcp_macros"];

/// The SDK's items this pack reads, after the module each is found in. A name
/// of the SDK's anywhere else (`rmcp::handler::server::tool`, a module) is not one.
const ITEMS: &[(&str, &str)] = &[
    ("rmcp", "tool"),
    ("rmcp", "prompt"),
    ("rmcp_macros", "tool"),
    ("rmcp_macros", "prompt"),
    ("model", "Tool"),
    ("model", "Prompt"),
    ("model", "Resource"),
    ("model", "RawResource"),
    ("model", "ResourceTemplate"),
    ("model", "RawResourceTemplate"),
    ("tool", "ToolBase"),
];

const DECLARATIONS: &[&str] = &["struct_item", "enum_item", "type_item", "trait_item", "union_item"];

/// How many `use`s of a file lead from one to the next (`use rmcp::model; use model::Tool;`).
const HOPS: usize = 4;

#[derive(Default)]
pub struct Names {
    /// A name, and the path it was bound to.
    bound: Vec<(String, String)>,
    globs: Vec<String>,
    /// The types the file declares, which a glob's do not replace.
    own: Vec<String>,
    spelt: bool,
}

impl Names {
    pub fn of(tree: &Tree, text: &str) -> Self {
        let mut out = Self::default();
        each_node(tree, |n| {
            if DECLARATIONS.contains(&n.kind()) {
                out.own.extend(n.child_by_field_name("name").map(|n| text_of(&n, text).to_owned()));
                return;
            }
            if n.kind() == "identifier" && CRATES.contains(&text_of(&n, text)) {
                out.spelt = true;
            }
            if n.kind() == "use_declaration" && !in_test(&n, text) {
                out.used(n, text);
            }
        });
        out
    }

    /// Every name one `use` binds.
    fn used(&mut self, declaration: Node, text: &str) {
        let mut stack = vec![declaration];
        while let Some(n) = stack.pop() {
            if !is_use_leaf(&n) {
                let mut cursor = n.walk();
                stack.extend(n.named_children(&mut cursor));
                continue;
            }
            let Some(target) = use_target(&n, text) else { continue };
            let path = target.strip_suffix("::self").unwrap_or(&target).to_owned();
            if n.kind() == "use_wildcard" {
                self.globs.push(path);
                continue;
            }
            let alias = n.parent().filter(|p| p.kind() == "use_as_clause").and_then(|p| p.child_by_field_name("alias"));
            let name = alias.map_or_else(|| last(&path), |a| text_of(&a, text)).to_owned();
            self.bound.push((name, path));
        }
    }

    /// Whether the file names the SDK in code at all.
    pub fn any(&self) -> bool {
        self.spelt
    }

    /// Whether a `use` binds `name`: a constant so named is another file's.
    pub fn binds(&self, name: &str) -> bool {
        self.bound.iter().any(|(n, _)| n == name)
    }

    /// The SDK's item `path` names, if it is one of `ITEMS`. A type two `use`s
    /// bind in different scopes, one of them not to the SDK, is in doubt: not read.
    pub fn item(&self, path: &str) -> Option<&'static str> {
        self.lead(&clean(path), HOPS)
    }

    fn lead(&self, path: &str, hops: usize) -> Option<&'static str> {
        let (first, rest) = path.split_once("::").map_or((path, None), |(f, r)| (f, Some(r)));
        let onto = |base: &str| rest.map_or_else(|| base.to_owned(), |r| format!("{base}::{r}"));
        // `use rmcp;` and `use x::rmcp;` bind `rmcp` to a path ending in it.
        let targets: Vec<&str> =
            self.bound.iter().filter(|(n, t)| n == first && t != first).map(|(_, t)| t.as_str()).collect();
        if !targets.is_empty() {
            let left = hops.checked_sub(1)?;
            let found: Vec<_> = targets.iter().map(|t| known(&onto(t)).or_else(|| self.lead(&onto(t), left))).collect();
            let one = found.iter().find_map(|f| *f)?;
            // An attribute may share its name with a module (`use crate::tool;`).
            let is_macro = one.starts_with(char::is_lowercase);
            return (is_macro || found.iter().all(|f| *f == Some(one))).then_some(one);
        }
        // A glob brings in a bare name, unless the file declares one itself.
        if rest.is_some() || self.own.iter().any(|o| o == first) {
            return known(path);
        }
        self.globs.iter().find_map(|g| known(&format!("{g}::{path}")))
    }
}

/// The item a whole path from a crate names. The SDK may be reached through a
/// crate that re-exports it (`other::rmcp::model::Tool`), but not through this
/// crate's own modules, whose `rmcp` may be anything.
fn known(path: &str) -> Option<&'static str> {
    let segments: Vec<&str> = path.split("::").collect();
    let own = matches!(segments.first(), Some(&("crate" | "self" | "super")));
    if own || !segments.iter().any(|s| CRATES.contains(s)) {
        return None;
    }
    let (item, before) = segments.split_last()?;
    let module = before.last()?;
    ITEMS.iter().find(|(m, i)| m == module && i == item).map(|(_, i)| *i)
}

fn last(path: &str) -> &str {
    path.rsplit("::").next().unwrap_or(path)
}
