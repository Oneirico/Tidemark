//! The `modules` capability for Go (see ../modules.rs): each path an `import`
//! names, as written. A Go import names a package by its full path
//! (`example.com/app/internal/db`), so a layer rule matches the specifier.
//!
//! A file's node is its package, its folder; `go.mod` says which prefix of
//! an import path is the repository's own, and so which folder it lands in
//! (`gomod.rs`). `rooted` stays unset: without `go.mod` an absolute path
//! names no folder, so `cycles`, which reads no manifest, follows only `./x`
//! imports in Go, and Go's compiler refuses an import cycle anyway. The
//! change map follows the rest through the manifest.
use crate::lang::Captures;
use crate::lang::modules::{Binds, Import, Modules, dotted_path, import_at, unquoted};

pub(in crate::lang) static CAP: Option<&Modules> = Some(&Modules {
    query: r"(import_spec path: (_) @target) @import",
    read,
    // Only GOPATH mode allows `./x`; read it as the other packs read one.
    relative: dotted_path,
    rooted: |_| None,
    module_id: Some(super::gomod::module_id),
    // An import is a declaration at the top of a file: Go has no other kind.
    cycles: true,
    items: false,
    declares: None,
    local: None,
    strings: r"[(interpreted_string_literal_content) (escape_sequence) (raw_string_literal_content)] @text",
    packages: Some(&super::gomod::PACKAGES),
    manifest: Some(&super::gomod::MANIFEST),
});

/// `_` and `.` imports load the package as surely as a named one does.
fn read(m: &Captures, text: &str) -> Option<Import> {
    let at = m.get("import")?;
    import_at(&at, unquoted(&m.get("target")?, text), Binds::Load)
}
