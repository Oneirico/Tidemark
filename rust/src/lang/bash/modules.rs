//! The `modules` capability for Bash (see ../modules.rs).
use crate::lang::Captures;
use crate::lang::modules::{Binds, Import, Modules, dotted_path, import_at, strip_any, unquoted};

pub(in crate::lang) static CAP: Option<&Modules> = Some(&Modules {
    query: QUERY,
    read,
    relative,
    rooted: |_| None,
    // A sourced path is often built from a variable: no graph to follow.
    module_id: None,
    cycles: true,
    items: false,
    declares: None,
    local: None,
    // A heredoc's first run of text, and all of one without expansions, has
    // no node of its own: `@body` is the heredoc less the code inside it.
    strings: r"
[(string_content) (raw_string) (ansi_c_string) (heredoc_content)] @text
(heredoc_body) @body
",
    packages: None,
    manifest: None,
});

// `source f` and `. f`: the file is the first argument.
const QUERY: &str = r#"
(command
  name: (command_name) @fn
  .
  argument: (_) @target
  (#match? @fn "^(source|\\.)$")) @import
"#;

fn read(m: &Captures, text: &str) -> Option<Import> {
    let at = m.get("import")?;
    import_at(&at, unquoted(&m.get("target")?, text), Binds::Load)
}

fn relative(target: &str, from: &str) -> Option<String> {
    dotted_path(target, from).map(|path| strip_any(&path, &[".bash", ".sh"]).to_owned())
}
