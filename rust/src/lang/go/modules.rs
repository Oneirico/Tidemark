//! The `modules` capability for Go (see ../modules.rs): each path an `import`
//! names, as written. A Go import names a package by its full path
//! (`example.com/app/internal/db`), so a layer rule matches the specifier.
//!
//! Not read yet: `go.mod`, which says which prefix is the repository's own
//! and so where an import lands (`rooted`, `manifest`) and which modules it
//! requires (`packages`, for `dependencies`). Without it no import resolves
//! to a file, and Go's own compiler refuses an import cycle, so there is no
//! graph for `cycles` to read (`module_id`).
use crate::lang::Captures;
use crate::lang::modules::{Binds, Import, Modules, dotted_path, import_at, unquoted};

pub(in crate::lang) static CAP: Option<&Modules> = Some(&Modules {
    query: r"(import_spec path: (_) @target) @import",
    read,
    // Only GOPATH mode allows `./x`; read it as the other packs read one.
    relative: dotted_path,
    rooted: |_| None,
    module_id: None,
    // An import is a declaration at the top of a file: Go has no other kind.
    local: None,
    strings: r"[(interpreted_string_literal_content) (escape_sequence) (raw_string_literal_content)] @text",
    packages: None,
    manifest: None,
});

/// `_` and `.` imports load the package as surely as a named one does.
fn read(m: &Captures, text: &str) -> Option<Import> {
    let at = m.get("import")?;
    import_at(&at, unquoted(&m.get("target")?, text), Binds::Load)
}
