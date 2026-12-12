//! The `modules` capability for Julia (see ../modules.rs).
use crate::lang::Captures;
use crate::lang::modules::{Binds, Import, Modules, dirname, import_at, join, unquoted};

pub(in crate::lang) static CAP: Option<&Modules> = Some(&Modules {
    query: QUERY,
    read,
    relative,
    rooted: |_| None,
    // `using` names a module, not a file, so there is no file graph to follow.
    module_id: None,
    local: None,
    strings: r"[(content) (escape_sequence)] @text",
    packages: Some(&super::packages::PACKAGES),
    manifest: None,
});

// Every module a `using` or `import` names (`using A, B.C`, `import D: f`,
// `import E as F`, `using ..G`), and each file an `include("…")` reads.
const QUERY: &str = r#"
(using_statement [(identifier) (scoped_identifier) (import_path)] @target) @import
(using_statement [(selected_import . (_) @target) (import_alias . (_) @target)]) @import
(import_statement [(identifier) (scoped_identifier) (import_path)] @target) @import
(import_statement [(selected_import . (_) @target) (import_alias . (_) @target)]) @import
(call_expression (identifier) @fn (argument_list . (string_literal) @target .) (#eq? @fn "include")) @import
"#;

fn read(m: &Captures, text: &str) -> Option<Import> {
    let at = m.get("import")?;
    import_at(&at, unquoted(&m.get("target")?, text), Binds::Load)
}

/// An included file is read relative to the including one.
fn relative(target: &str, from: &str) -> Option<String> {
    let file = target.strip_suffix(".jl").filter(|_| !target.starts_with('/'))?;
    Some(join(dirname(from), file))
}
