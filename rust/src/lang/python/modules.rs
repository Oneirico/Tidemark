//! The `modules` capability for Python (see ../modules.rs).
use tree_sitter::Node;

use crate::lang::modules::{Binds, Import, Modules, dirname, import_at, join, strip_any};
use crate::lang::{Captures, text_of};

pub(in crate::lang) static CAP: Option<&Modules> = Some(&Modules {
    query: QUERY,
    read,
    relative,
    rooted,
    module_id: Some(module_id),
    strings: r"(string_content) @text",
});

// `from __future__ import …` is a compiler directive, not a module.
const QUERY: &str = r"
(import_statement name: [(dotted_name) @target (aliased_import name: (dotted_name) @target)]) @import
(import_from_statement module_name: (_) @target) @import
";

fn read(m: &Captures, text: &str) -> Option<Import> {
    let at = m.get("import")?;
    let target: String = text_of(&m.get("target")?, text).chars().filter(|c| !c.is_whitespace()).collect();
    let binds = if deferred(&at, text) { Binds::Deferred } else { Binds::Load };
    let mut import = import_at(&at, target, binds)?;
    import.submodules = submodules(&at, &import.target, text);
    Some(import)
}

/// `from pkg import a, b as c`: `pkg.a`, `pkg.b`, each of which may be a
/// module rather than a name `pkg/__init__` binds (#120).
fn submodules(at: &Node, module: &str, text: &str) -> Vec<String> {
    if at.kind() != "import_from_statement" {
        return Vec::new();
    }
    let mut cursor = at.walk();
    let names: Vec<Node> = at.children_by_field_name("name", &mut cursor).collect();
    names
        .iter()
        .filter_map(|n| if n.kind() == "aliased_import" { n.child_by_field_name("name") } else { Some(*n) })
        .map(|n| {
            let name = text_of(&n, text);
            if module.ends_with('.') { format!("{module}{name}") } else { format!("{module}.{name}") }
        })
        .collect()
}

/// An import inside a function, or under `if TYPE_CHECKING:`, is how a cycle
/// is broken in Python; one in a `try` at module level still runs at load.
fn deferred(node: &Node, text: &str) -> bool {
    let mut at = node.parent();
    while let Some(n) = at {
        let typing = n.kind() == "if_statement"
            && n.child_by_field_name("condition").is_some_and(|c| text_of(&c, text).contains("TYPE_CHECKING"));
        if n.kind() == "function_definition" || typing {
            return true;
        }
        at = n.parent();
    }
    false
}

/// `.a.b` from `pkg/m.py` is `pkg/a/b`; each further dot climbs a directory.
fn relative(target: &str, from: &str) -> Option<String> {
    let name = target.strip_prefix('.')?;
    let mut dir = dirname(from);
    let name = name.trim_start_matches(|c| {
        let dot = c == '.';
        if dot {
            dir = dirname(dir);
        }
        dot
    });
    Some(join(dir, &name.replace('.', "/")))
}

fn rooted(target: &str) -> Option<String> {
    (!target.starts_with('.')).then(|| target.replace('.', "/"))
}

fn module_id(path: &str) -> String {
    let bare = strip_any(path, &[".pyi", ".py"]);
    bare.strip_suffix("/__init__").unwrap_or(bare).to_owned()
}
